#include "fluctus_cursor_effect.h"

#include "core/output.h"
#include "core/rect.h"
#include "cursor.h"
#include "cursorsource.h"
#include "effect/effecthandler.h"
#include "input.h"
#include "input_event.h"
#include "scene/imageitem.h"
#include "scene/item.h"
#include "scene/workspacescene.h"

#include <QDebug>
#include <QDir>
#include <QImage>
#include <QStandardPaths>
#include <QStringList>

#include <algorithm>
#include <cerrno>
#include <cstring>

#include <fcntl.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>

namespace KWin
{

namespace
{
// Must stay in sync with `crates/cursor-kwin-engine/src/protocol.rs`.
constexpr quint32 kShmMagic = 0x464C4355;
constexpr quint32 kShmVersion = 1;
constexpr size_t kShmHeaderSize = 64;
constexpr quint32 kMaxEdge = 256;
constexpr size_t kShmSlotSize = size_t(kMaxEdge) * kMaxEdge * 4;
constexpr size_t kShmSlotCount = 3;
constexpr size_t kShmTotalSize = kShmHeaderSize + kShmSlotSize * kShmSlotCount;
constexpr size_t kShmSeqOffset = 32;

constexpr quint32 kMsgMotion = 1;
constexpr quint32 kMsgButton = 2;
constexpr quint32 kMsgAxis = 3;
constexpr quint32 kMsgKind = 4;
constexpr quint32 kMsgSuspend = 5;
constexpr quint32 kMsgResume = 6;
constexpr quint32 kMsgScale = 7;
constexpr quint32 kMsgFrameReady = 100;
constexpr quint32 kMsgYield = 101;

quint32 readU32(const void *base, size_t offset)
{
    quint32 value = 0;
    std::memcpy(&value, static_cast<const char *>(base) + offset, sizeof value);
    return value;
}

void writeU32(void *base, size_t offset, quint32 value)
{
    std::memcpy(static_cast<char *>(base) + offset, &value, sizeof value);
}

quint32 readMessageU32(const QByteArray &buffer, int offset)
{
    quint32 value = 0;
    std::memcpy(&value, buffer.constData() + offset, sizeof value);
    return value;
}

void appendU32(QByteArray &payload, quint32 value)
{
    payload.append(reinterpret_cast<const char *>(&value), sizeof value);
}

void appendI32(QByteArray &payload, qint32 value)
{
    payload.append(reinterpret_cast<const char *>(&value), sizeof value);
}

void appendF32(QByteArray &payload, float value)
{
    payload.append(reinterpret_cast<const char *>(&value), sizeof value);
}

QString runtimeDirectory()
{
    const QString xdg = qEnvironmentVariable("XDG_RUNTIME_DIR");
    if (!xdg.isEmpty() && QDir(xdg).exists()) {
        return xdg;
    }
    return QDir::tempPath();
}
} // namespace

FluctusCursorEffect::FluctusCursorEffect()
{
    m_pointer = effects->cursorPos();
    m_suspended = effects->isScreenLocked();

    input()->installInputEventSpy(this);
    connect(effects, &EffectsHandler::screenLockingChanged, this, &FluctusCursorEffect::onScreenLockingChanged);
    if (Cursor *mouse = Cursors::self()->mouse()) {
        connect(mouse, &Cursor::cursorChanged, this, [this]() {
            sendKind();
        });
    }

    const QString base = runtimeDirectory() + QStringLiteral("/fluctuscursor-kwin-%1").arg(::getpid());
    m_socketPath = base + QStringLiteral(".sock");
    m_shmPath = base + QStringLiteral(".shm");

    updateScale();
    setupSharedMemory();
    startListening();
    startEngine();

    qWarning() << "[fluctuscursor] effect loaded socket=" << m_socketPath << "shm=" << m_shmPath;
}

FluctusCursorEffect::~FluctusCursorEffect()
{
    m_shuttingDown = true;
    input()->uninstallInputEventSpy(this);
    setCursorHidden(false);

    if (m_clientNotifier) {
        m_clientNotifier->setEnabled(false);
        delete m_clientNotifier;
        m_clientNotifier = nullptr;
    }
    if (m_acceptNotifier) {
        m_acceptNotifier->setEnabled(false);
        delete m_acceptNotifier;
        m_acceptNotifier = nullptr;
    }
    if (m_clientFd >= 0) {
        ::close(m_clientFd);
        m_clientFd = -1;
    }
    if (m_listenFd >= 0) {
        ::close(m_listenFd);
        m_listenFd = -1;
    }
    // Closing the control socket above asks the engine to exit on its own.
    if (m_engine.state() != QProcess::NotRunning) {
        if (!m_engine.waitForFinished(300)) {
            m_engine.terminate();
            if (!m_engine.waitForFinished(500)) {
                m_engine.kill();
                m_engine.waitForFinished(200);
            }
        }
    }
    if (m_item) {
        delete m_item.data();
        m_item.clear();
    }
    if (m_shm) {
        ::munmap(m_shm, m_shmSize);
        m_shm = nullptr;
    }
    if (!m_socketPath.isEmpty()) {
        ::unlink(m_socketPath.toLocal8Bit().constData());
    }
    if (!m_shmPath.isEmpty()) {
        ::unlink(m_shmPath.toLocal8Bit().constData());
    }
}

void FluctusCursorEffect::reconfigure(ReconfigureFlags)
{
    updateScale();
}

bool FluctusCursorEffect::isActive() const
{
    return !m_yielded && !m_suspended;
}

bool FluctusCursorEffect::blocksDirectScanout() const
{
    return !m_yielded && !m_suspended;
}

void FluctusCursorEffect::setupSharedMemory()
{
    const QByteArray path = m_shmPath.toLocal8Bit();
    const int fd = ::open(path.constData(), O_RDWR | O_CREAT | O_TRUNC | O_CLOEXEC, 0600);
    if (fd < 0) {
        qWarning() << "[fluctuscursor] failed to create shared frame file:" << std::strerror(errno);
        return;
    }
    if (::ftruncate(fd, static_cast<off_t>(kShmTotalSize)) != 0) {
        qWarning() << "[fluctuscursor] failed to size shared frame file:" << std::strerror(errno);
        ::close(fd);
        return;
    }
    void *mapping = ::mmap(nullptr, kShmTotalSize, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    ::close(fd);
    if (mapping == MAP_FAILED) {
        qWarning() << "[fluctuscursor] failed to map shared frame file:" << std::strerror(errno);
        return;
    }
    m_shm = mapping;
    m_shmSize = kShmTotalSize;
    std::memset(m_shm, 0, kShmHeaderSize);
    writeU32(m_shm, 0, kShmMagic);
    writeU32(m_shm, 4, kShmVersion);
    writeU32(m_shm, 8, 0);
    writeU32(m_shm, 12, 0);
    writeU32(m_shm, 16, 0);
    writeU32(m_shm, 24, static_cast<quint32>(kShmSlotSize));
    writeU32(m_shm, 28, static_cast<quint32>(kShmSlotCount));
}

void FluctusCursorEffect::startListening()
{
    const QByteArray path = m_socketPath.toLocal8Bit();
    sockaddr_un address{};
    address.sun_family = AF_UNIX;
    if (path.size() >= static_cast<int>(sizeof(address.sun_path))) {
        qWarning() << "[fluctuscursor] socket path is too long";
        return;
    }
    std::memcpy(address.sun_path, path.constData(), static_cast<size_t>(path.size()) + 1);

    m_listenFd = ::socket(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
    if (m_listenFd < 0) {
        qWarning() << "[fluctuscursor] socket() failed:" << std::strerror(errno);
        return;
    }
    ::unlink(path.constData());
    if (::bind(m_listenFd, reinterpret_cast<sockaddr *>(&address), sizeof(address)) != 0) {
        qWarning() << "[fluctuscursor] bind() failed:" << std::strerror(errno);
        ::close(m_listenFd);
        m_listenFd = -1;
        return;
    }
    if (::listen(m_listenFd, 4) != 0) {
        qWarning() << "[fluctuscursor] listen() failed:" << std::strerror(errno);
        ::close(m_listenFd);
        m_listenFd = -1;
        return;
    }
    m_acceptNotifier = new QSocketNotifier(m_listenFd, QSocketNotifier::Read, this);
    connect(m_acceptNotifier, &QSocketNotifier::activated, this, [this]() {
        onNewConnection();
    });
}

void FluctusCursorEffect::startEngine()
{
    QString program = qEnvironmentVariable("FLUCTUS_KWIN_ENGINE");
    if (program.isEmpty()) {
        program = QStandardPaths::findExecutable(QStringLiteral("fluctuscursor-kwin-engine"));
    }
    if (program.isEmpty()) {
        qWarning() << "[fluctuscursor] engine binary not found; export FLUCTUS_KWIN_ENGINE";
        return;
    }
    QStringList arguments{QStringLiteral("--socket"), m_socketPath, QStringLiteral("--shm"), m_shmPath};
    const QString config = qEnvironmentVariable("FLUCTUS_CURSOR_CONFIG");
    if (!config.isEmpty()) {
        arguments << QStringLiteral("--config") << config;
    }
    m_engine.setProgram(program);
    m_engine.setArguments(arguments);
    m_engine.setProcessChannelMode(QProcess::ForwardedChannels);
    connect(&m_engine, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (m_shuttingDown && error == QProcess::Crashed) {
            return;
        }
        qWarning() << "[fluctuscursor] engine process error:" << error;
    });
    m_engine.start();
    if (!m_engine.waitForStarted(500)) {
        qWarning() << "[fluctuscursor] failed to start engine:" << program << m_engine.errorString();
    }
}

void FluctusCursorEffect::onNewConnection()
{
    const int fd = ::accept4(m_listenFd, nullptr, nullptr, SOCK_NONBLOCK | SOCK_CLOEXEC);
    if (fd < 0) {
        return;
    }
    if (m_clientFd >= 0) {
        if (m_clientNotifier) {
            m_clientNotifier->setEnabled(false);
            delete m_clientNotifier;
            m_clientNotifier = nullptr;
        }
        ::close(m_clientFd);
        m_clientFd = -1;
    }
    m_clientFd = fd;
    m_readBuffer.clear();
    m_clientNotifier = new QSocketNotifier(m_clientFd, QSocketNotifier::Read, this);
    connect(m_clientNotifier, &QSocketNotifier::activated, this, [this]() {
        onClientData();
    });
    m_connected = true;
    m_sentScale = -1.0;
    updateScale();
    if (m_suspended) {
        sendFrame(kMsgSuspend);
    }
    sendKind();
    qWarning() << "[fluctuscursor] engine connected";
}

void FluctusCursorEffect::onClientData()
{
    char chunk[4096];
    for (;;) {
        const ssize_t count = ::read(m_clientFd, chunk, sizeof chunk);
        if (count > 0) {
            m_readBuffer.append(chunk, static_cast<int>(count));
            continue;
        }
        if (count == 0) {
            handleDisconnect();
            return;
        }
        if (errno == EINTR) {
            continue;
        }
        if (errno == EAGAIN || errno == EWOULDBLOCK) {
            break;
        }
        handleDisconnect();
        return;
    }

    int offset = 0;
    while (m_readBuffer.size() - offset >= 8) {
        const quint32 type = readMessageU32(m_readBuffer, offset);
        const quint32 length = readMessageU32(m_readBuffer, offset + 4);
        if (length > 4096) {
            m_readBuffer.clear();
            break;
        }
        if (m_readBuffer.size() - offset < 8 + static_cast<int>(length)) {
            break;
        }
        if (type == kMsgFrameReady) {
            handleFrameReady();
        } else if (type == kMsgYield) {
            handleYield();
        }
        offset += 8 + static_cast<int>(length);
    }
    if (offset > 0) {
        m_readBuffer.remove(0, offset);
    }
}

void FluctusCursorEffect::handleDisconnect()
{
    qWarning() << "[fluctuscursor] engine disconnected";
    if (m_clientNotifier) {
        m_clientNotifier->setEnabled(false);
        delete m_clientNotifier;
        m_clientNotifier = nullptr;
    }
    if (m_clientFd >= 0) {
        ::close(m_clientFd);
        m_clientFd = -1;
    }
    m_connected = false;
    handleYield();
}

void FluctusCursorEffect::sendFrame(quint32 type, const QByteArray &payload)
{
    if (m_clientFd < 0) {
        return;
    }
    QByteArray message;
    message.reserve(8 + payload.size());
    appendU32(message, type);
    appendU32(message, static_cast<quint32>(payload.size()));
    message.append(payload);
    const ssize_t written = ::write(m_clientFd, message.constData(), static_cast<size_t>(message.size()));
    // Best effort: non-blocking writes to the engine never stall the compositor.
    Q_UNUSED(written);
}

void FluctusCursorEffect::sendKind()
{
    if (m_clientFd < 0) {
        return;
    }
    QByteArray name;
    if (Cursor *mouse = Cursors::self()->mouse()) {
        if (auto *shape = qobject_cast<ShapeCursorSource *>(mouse->source())) {
            name = shape->shape();
        }
    }
    sendFrame(kMsgKind, name);
}

void FluctusCursorEffect::updateScale()
{
    double scale = 1.0;
    if (LogicalOutput *output = effects->screenAt(flooredPoint(m_pointer))) {
        scale = output->scale();
    }
    m_scale = scale;
    if (m_clientFd >= 0 && scale != m_sentScale) {
        m_sentScale = scale;
        QByteArray payload;
        appendF32(payload, static_cast<float>(scale));
        sendFrame(kMsgScale, payload);
    }
}

void FluctusCursorEffect::setCursorHidden(bool hidden)
{
    if (hidden == m_hidden) {
        return;
    }
    if (hidden) {
        effects->hideCursor();
    } else {
        effects->showCursor();
    }
    m_hidden = hidden;
}

void FluctusCursorEffect::handleYield()
{
    m_yielded = true;
    if (m_item) {
        m_item->setVisible(false);
    }
    setCursorHidden(false);
    effects->addRepaintFull();
}

void FluctusCursorEffect::ensureOverlayItem()
{
    if (m_item || !effects->scene() || !effects->scene()->overlayItem()) {
        return;
    }
    m_item = new ImageItem(effects->scene()->overlayItem());
    const int cursorZ = effects->scene()->cursorItem() ? effects->scene()->cursorItem()->z() : 1;
    m_item->setZ(std::max(1, cursorZ) + 1);
    m_item->setVisible(false);
}

void FluctusCursorEffect::handleFrameReady()
{
    if (m_shuttingDown || !m_shm || m_suspended) {
        return;
    }
    const quint64 seq = __atomic_load_n(
        reinterpret_cast<const quint64 *>(static_cast<const char *>(m_shm) + kShmSeqOffset),
        __ATOMIC_ACQUIRE);
    if (seq == 0 || seq == m_lastSeq) {
        return;
    }
    m_lastSeq = seq;
    if (readU32(m_shm, 16) != 1) {
        return;
    }
    const quint32 width = readU32(m_shm, 8);
    const quint32 height = readU32(m_shm, 12);
    if (width == 0 || height == 0 || width > kMaxEdge || height > kMaxEdge) {
        return;
    }
    const size_t slot = static_cast<size_t>(seq % kShmSlotCount);
    const char *pixels = static_cast<const char *>(m_shm) + kShmHeaderSize + slot * kShmSlotSize;
    QImage image(static_cast<int>(width), static_cast<int>(height), QImage::Format_RGBA8888_Premultiplied);
    if (image.isNull()) {
        return;
    }
    for (quint32 row = 0; row < height; ++row) {
        std::memcpy(image.scanLine(static_cast<int>(row)),
                    pixels + static_cast<size_t>(row) * width * 4,
                    static_cast<size_t>(width) * 4);
    }
    image.setDevicePixelRatio(m_scale);

    ensureOverlayItem();
    if (!m_item) {
        return;
    }
    m_logicalSize = image.deviceIndependentSize();
    m_item->setSize(m_logicalSize);
    m_item->setImage(image);
    m_yielded = false;
    setCursorHidden(true);
    updateOverlayPosition();
    m_item->setVisible(true);
    const QPointF topLeft(m_pointer.x() - m_logicalSize.width() / 2.0,
                          m_pointer.y() - m_logicalSize.height() / 2.0);
    effects->addRepaint(RectF(topLeft, topLeft + QPointF(m_logicalSize.width(), m_logicalSize.height())));
}

void FluctusCursorEffect::updateOverlayPosition()
{
    if (!m_item || m_yielded || m_suspended || m_logicalSize.isEmpty()) {
        return;
    }
    m_item->setPosition(m_pointer - QPointF(m_logicalSize.width() / 2.0, m_logicalSize.height() / 2.0));
}

void FluctusCursorEffect::onScreenLockingChanged(bool locked)
{
    m_suspended = locked;
    if (locked) {
        if (m_item) {
            m_item->setVisible(false);
        }
        setCursorHidden(false);
        sendFrame(kMsgSuspend);
    } else {
        sendFrame(kMsgResume);
    }
    effects->addRepaintFull();
}

void FluctusCursorEffect::pointerMotion(PointerMotionEvent *event)
{
    m_pointer = event->position;
    updateScale();
    if (!m_connected || m_suspended) {
        return;
    }
    quint32 buttons = 0;
    if (event->buttons & Qt::LeftButton) {
        buttons |= 1;
    }
    if (event->buttons & Qt::RightButton) {
        buttons |= 2;
    }
    if (event->buttons & Qt::MiddleButton) {
        buttons |= 4;
    }
    QByteArray payload;
    appendU32(payload, buttons);
    appendF32(payload, static_cast<float>(event->position.x()));
    appendF32(payload, static_cast<float>(event->position.y()));
    sendFrame(kMsgMotion, payload);
    updateOverlayPosition();
}

void FluctusCursorEffect::pointerButton(PointerButtonEvent *event)
{
    m_pointer = event->position;
    if (!m_connected || m_suspended) {
        return;
    }
    quint32 button = 0xFFFFFFFF;
    if (event->button == Qt::LeftButton) {
        button = 0;
    } else if (event->button == Qt::RightButton) {
        button = 1;
    } else if (event->button == Qt::MiddleButton) {
        button = 2;
    }
    if (button == 0xFFFFFFFF) {
        return;
    }
    QByteArray payload;
    appendU32(payload, button);
    appendU32(payload, event->state == PointerButtonState::Pressed ? 1u : 0u);
    appendF32(payload, static_cast<float>(event->position.x()));
    appendF32(payload, static_cast<float>(event->position.y()));
    sendFrame(kMsgButton, payload);
    updateOverlayPosition();
}

void FluctusCursorEffect::pointerAxis(PointerAxisEvent *event)
{
    m_pointer = event->position;
    if (!m_connected || m_suspended || event->orientation != Qt::Vertical) {
        return;
    }
    qint32 v120 = event->deltaV120 != 0 ? event->deltaV120 : static_cast<qint32>(qRound(event->delta * 8.0));
    if (v120 == 0) {
        return;
    }
    QByteArray payload;
    appendI32(payload, v120);
    appendF32(payload, static_cast<float>(event->position.x()));
    appendF32(payload, static_cast<float>(event->position.y()));
    sendFrame(kMsgAxis, payload);
}

} // namespace KWin
