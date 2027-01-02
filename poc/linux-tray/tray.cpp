#include <KStatusNotifierItem>

#include <QAction>
#include <QApplication>
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QFileInfo>
#include <QIcon>
#include <QLockFile>
#include <QMenu>
#include <QProcess>
#include <QProcessEnvironment>
#include <QStandardPaths>
#include <QString>
#include <QTimer>

#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>

#include <cstring>

namespace
{
const QString kEffectName = QStringLiteral("fluctuscursor");
const QString kKWinService = QStringLiteral("org.kde.KWin");
const QString kEffectsPath = QStringLiteral("/Effects");
const QString kEffectsInterface = QStringLiteral("org.kde.kwin.Effects");
constexpr qint64 kOpenDebounceMs = 400;

QString runtimeDir()
{
    const QString xdg = qEnvironmentVariable("XDG_RUNTIME_DIR");
    if (!xdg.isEmpty() && QDir(xdg).exists()) {
        return xdg;
    }
    const QString fallback =
        QDir::tempPath() + QStringLiteral("/filide-fluctus-cursor-%1").arg(::getuid());
    QDir().mkpath(fallback);
    ::chmod(fallback.toLocal8Bit().constData(), 0700);
    return fallback;
}

bool focusExistingSettingsWindow()
{
    const QByteArray sockPath =
        (runtimeDir() + QStringLiteral("/filide-fluctus-cursor-gui.sock")).toLocal8Bit();
    sockaddr_un addr{};
    addr.sun_family = AF_UNIX;
    if (sockPath.size() >= static_cast<int>(sizeof(addr.sun_path))) {
        return false;
    }
    std::memcpy(addr.sun_path, sockPath.constData(), static_cast<size_t>(sockPath.size()) + 1);

    const int fd = ::socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (fd < 0) {
        return false;
    }
    timeval tv{};
    tv.tv_usec = 200000;
    ::setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
    ::setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));

    bool sent = false;
    if (::connect(fd, reinterpret_cast<const sockaddr *>(&addr), sizeof(addr)) == 0) {
        static constexpr char kFocusMsg[] = "FOCUS\n";
        const ssize_t written = ::write(fd, kFocusMsg, sizeof(kFocusMsg) - 1);
        sent = written == static_cast<ssize_t>(sizeof(kFocusMsg) - 1);
    }
    ::close(fd);
    return sent;
}

bool startSettingsProcess(const QString &binary, const QStringList &extraArgs,
                          const QString &activationToken)
{
    const QString systemdRun = QStandardPaths::findExecutable(QStringLiteral("systemd-run"));
    QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
    if (!activationToken.isEmpty()) {
        env.insert(QStringLiteral("XDG_ACTIVATION_TOKEN"), activationToken);
    }

    QStringList appArgs{QStringLiteral("--gui")};
    appArgs.append(extraArgs);

    QProcess process;
    process.setProcessEnvironment(env);
    if (!systemdRun.isEmpty()) {
        QStringList args{QStringLiteral("--user"), QStringLiteral("--scope"),
                         QStringLiteral("--collect"), QStringLiteral("--"), binary};
        args.append(appArgs);
        process.setProgram(systemdRun);
        process.setArguments(args);
    } else {
        process.setProgram(binary);
        process.setArguments(appArgs);
    }
    return process.startDetached();
}

QString settingsBinary()
{
    const QString fromEnv = qEnvironmentVariable("FLUCTUS_CURSOR_APP");
    if (!fromEnv.isEmpty() && QFileInfo::exists(fromEnv)) {
        return fromEnv;
    }
    const QString found = QStandardPaths::findExecutable(QStringLiteral("Filide-Fluctus-Cursor"));
    if (!found.isEmpty()) {
        return found;
    }
    const QString fallback = QDir::homePath() + QStringLiteral("/.local/bin/Filide-Fluctus-Cursor");
    if (QFileInfo::exists(fallback)) {
        return fallback;
    }
    return QString();
}

bool openOrFocusSettings(const QString &importPath, const QString &activationToken,
                         KStatusNotifierItem *item)
{
    if (importPath.isEmpty() && focusExistingSettingsWindow()) {
        return true;
    }
    const QString binary = settingsBinary();
    if (binary.isEmpty()) {
        if (item) {
            item->showMessage(QStringLiteral("Filide Fluctus Cursor"),
                              QStringLiteral("Não foi possível localizar o aplicativo de configurações Filide-Fluctus-Cursor"),
                              QStringLiteral("dialog-information"));
        }
        return false;
    }
    QStringList extraArgs;
    if (!importPath.isEmpty()) {
        extraArgs.append(importPath);
    }
    if (!startSettingsProcess(binary, extraArgs, activationToken)) {
        if (item) {
            item->showMessage(QStringLiteral("Filide Fluctus Cursor"),
                              QStringLiteral("Não foi possível iniciar as configurações do Filide-Fluctus-Cursor"),
                              QStringLiteral("dialog-warning"));
        }
        return false;
    }
    return true;
}

QString iconPath()
{
    const QString fromEnv = qEnvironmentVariable("FLUCTUS_TRAY_ICON");
    if (!fromEnv.isEmpty() && QFileInfo::exists(fromEnv)) {
        return fromEnv;
    }
    const QString located = QStandardPaths::locate(
        QStandardPaths::GenericDataLocation,
        QStringLiteral("icons/hicolor/256x256/apps/filide-fluctus-cursor.png"));
    if (!located.isEmpty()) {
        return located;
    }
    const QString system =
        QStringLiteral("/usr/share/icons/hicolor/256x256/apps/filide-fluctus-cursor.png");
    if (QFileInfo::exists(system)) {
        return system;
    }
    return QString();
}

QDBusMessage callEffects(const QString &method, const QVariantList &arguments)
{
    QDBusMessage message =
        QDBusMessage::createMethodCall(kKWinService, kEffectsPath, kEffectsInterface, method);
    message.setArguments(arguments);
    return QDBusConnection::sessionBus().call(message, QDBus::Block, 3000);
}

bool isEffectLoaded()
{
    const QDBusMessage reply = callEffects(QStringLiteral("isEffectLoaded"), {kEffectName});
    return reply.type() == QDBusMessage::ReplyMessage && !reply.arguments().isEmpty()
        && reply.arguments().constFirst().toBool();
}

bool setEffectLoaded(bool loaded)
{
    const QDBusMessage reply = callEffects(
        loaded ? QStringLiteral("loadEffect") : QStringLiteral("unloadEffect"), {kEffectName});
    if (reply.type() != QDBusMessage::ReplyMessage) {
        return false;
    }
    if (loaded && !reply.arguments().isEmpty()) {
        return reply.arguments().constFirst().toBool();
    }
    return true;
}

QString autostartPath()
{
    QString configHome = qEnvironmentVariable("XDG_CONFIG_HOME");
    if (configHome.isEmpty()) {
        configHome = QDir::homePath() + QStringLiteral("/.config");
    }
    return configHome + QStringLiteral("/autostart/filide-fluctus-cursor-tray.desktop");
}

void setAutostart(bool enabled)
{
    const QString path = autostartPath();
    if (!enabled) {
        QFile::remove(path);
        return;
    }
    QDir().mkpath(QFileInfo(path).absolutePath());
    QFile file(path);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
        return;
    }
    const QString entry = QStringLiteral("[Desktop Entry]\n"
                                         "Type=Application\n"
                                         "Name=Filide Fluctus Cursor Tray\n"
                                         "Comment=System tray controls for the Filide Fluctus Cursor KWin effect\n"
                                         "Exec=%1\n"
                                         "Icon=filide-fluctus-cursor\n"
                                         "Terminal=false\n"
                                         "NoDisplay=true\n"
                                         "X-KDE-autostart-after=panel\n")
                              .arg(QCoreApplication::applicationFilePath());
    file.write(entry.toUtf8());
}
} // namespace

int main(int argc, char **argv)
{
    QApplication app(argc, argv);
    app.setApplicationName(QStringLiteral("fluctus-cursor-tray"));
    app.setApplicationDisplayName(QStringLiteral("Filide Fluctus Cursor"));
    app.setQuitOnLastWindowClosed(false);

    bool launchMode = false;
    QString importPath;
    const QStringList args = app.arguments();
    for (int i = 1; i < args.size(); ++i) {
        const QString &arg = args.at(i);
        if (arg == QStringLiteral("--launch")) {
            launchMode = true;
        } else if (importPath.isEmpty() && !arg.startsWith(QLatin1Char('-'))) {
            importPath = arg;
        }
    }

    QLockFile lockFile(runtimeDir() + QStringLiteral("/fluctus-cursor-tray.lock"));
    lockFile.setStaleLockTime(0);
    if (!lockFile.tryLock(100)) {
        if (launchMode || !importPath.isEmpty()) {
            openOrFocusSettings(importPath, qEnvironmentVariable("XDG_ACTIVATION_TOKEN"), nullptr);
        }
        return 0;
    }

    const QString icon = iconPath();

    KStatusNotifierItem item(QStringLiteral("fluctus-cursor-tray"));
    item.setCategory(KStatusNotifierItem::ApplicationStatus);
    item.setTitle(QStringLiteral("Filide Fluctus Cursor"));
    if (!icon.isEmpty()) {
        item.setIconByPixmap(QIcon(icon));
        item.setToolTip(QIcon(icon), QStringLiteral("Filide Fluctus Cursor"),
                        QStringLiteral("Clique esquerdo para abrir configurações, clique direito para abrir o menu"));
    } else {
        item.setIconByName(QStringLiteral("input-mouse"));
    }

    item.setStandardActionsEnabled(false);

    // KStatusNotifierItem takes ownership of the context menu and deletes it in its destructor.
    auto *menu = new QMenu();
    QAction *openAction = menu->addAction(QStringLiteral("Abrir configurações"));
    QAction *toggleAction = menu->addAction(QStringLiteral("Pausar cursor dinâmico"));
    QAction *autostartAction = menu->addAction(QStringLiteral("Iniciar bandeja ao entrar"));
    autostartAction->setCheckable(true);
    autostartAction->setChecked(QFileInfo::exists(autostartPath()));
    menu->addSeparator();
    QAction *quitAction = menu->addAction(QStringLiteral("Sair e restaurar cursor"));

    const auto refreshToggle = [toggleAction]() {
        const bool connected = QDBusConnection::sessionBus().isConnected();
        toggleAction->setEnabled(connected);
        if (!connected) {
            toggleAction->setText(QStringLiteral("KWin indisponível"));
            return;
        }
        toggleAction->setText(isEffectLoaded()
                                  ? QStringLiteral("Pausar cursor dinâmico (restaurar cursor nativo)")
                                  : QStringLiteral("Retomar cursor dinâmico"));
    };
    QObject::connect(menu, &QMenu::aboutToShow, &app, refreshToggle);
    refreshToggle();

    QElapsedTimer lastOpenTimer;
    QObject::connect(openAction, &QAction::triggered, &app, [&item, &lastOpenTimer]() {
        if (lastOpenTimer.isValid() && lastOpenTimer.elapsed() < kOpenDebounceMs) {
            return;
        }
        lastOpenTimer.start();
        openOrFocusSettings(QString(), item.providedToken(), &item);
    });

    QObject::connect(toggleAction, &QAction::triggered, &app, [&item, refreshToggle]() {
        const bool loaded = isEffectLoaded();
        if (!setEffectLoaded(!loaded)) {
            item.showMessage(QStringLiteral("Filide Fluctus Cursor"),
                             QStringLiteral("Não foi possível alternar o cursor dinâmico: confirme se o efeito KWin fluctuscursor está instalado"),
                             QStringLiteral("dialog-warning"));
        }
        refreshToggle();
    });

    QObject::connect(autostartAction, &QAction::toggled, &app, [](bool checked) {
        setAutostart(checked);
    });

    QObject::connect(quitAction, &QAction::triggered, &app, [&app]() {
        if (QDBusConnection::sessionBus().isConnected() && isEffectLoaded()) {
            setEffectLoaded(false);
        }
        app.quit();
    });

    QObject::connect(&item, &KStatusNotifierItem::activateRequested, &app,
                     [openAction](bool /*active*/, const QPoint & /*pos*/) {
                         openAction->trigger();
                     });

    item.setContextMenu(menu);
    item.setStatus(KStatusNotifierItem::Active);

    const QString launchToken = qEnvironmentVariable("XDG_ACTIVATION_TOKEN");
    if (launchMode) {
        bool effectReady = false;
        if (QDBusConnection::sessionBus().isConnected()) {
            if (!isEffectLoaded()) {
                setEffectLoaded(true);
                refreshToggle();
            }
            effectReady = isEffectLoaded();
        }
        if (effectReady) {
            if (!importPath.isEmpty()) {
                openOrFocusSettings(importPath, launchToken, &item);
            } else {
                QTimer::singleShot(0, &app, [&item]() {
                    item.showMessage(QStringLiteral("Filide Fluctus Cursor"),
                                     QStringLiteral("O cursor dinâmico está em segundo plano; clique com o botão esquerdo no ícone da bandeja para abrir configurações"),
                                     QStringLiteral("dialog-information"), 3000);
                });
            }
        } else {
            openOrFocusSettings(importPath, launchToken, &item);
        }
    } else if (!importPath.isEmpty()) {
        openOrFocusSettings(importPath, launchToken, &item);
    }

    return app.exec();
}
