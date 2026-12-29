#pragma once

#include <effect/effect.h>
#include <input_event_spy.h>

#include <QByteArray>
#include <QProcess>
#include <QPointF>
#include <QPointer>
#include <QSizeF>
#include <QSocketNotifier>
#include <QString>

namespace KWin
{

class ImageItem;

// Thin display layer for the Fluctus Cursor engine. It forwards pointer input to
// a side-car Rust process over a Unix socket and draws the frames that process
// publishes into shared memory. The system cursor is hidden only while a frame
// is actually available.
class FluctusCursorEffect : public Effect, public InputEventSpy
{
    Q_OBJECT

public:
    FluctusCursorEffect();
    ~FluctusCursorEffect() override;

    void reconfigure(ReconfigureFlags flags) override;
    bool isActive() const override;
    bool blocksDirectScanout() const override;

    void pointerMotion(PointerMotionEvent *event) override;
    void pointerButton(PointerButtonEvent *event) override;
    void pointerAxis(PointerAxisEvent *event) override;

private:
    void setupSharedMemory();
    void startListening();
    void startEngine();
    void onNewConnection();
    void onClientData();
    void handleDisconnect();
    void sendFrame(quint32 type, const QByteArray &payload = QByteArray());
    void sendKind();
    void updateScale();
    void setCursorHidden(bool hidden);
    void handleYield();
    void handleFrameReady();
    void updateOverlayPosition();
    void ensureOverlayItem();
    void onScreenLockingChanged(bool locked);

    QPointF m_pointer;

    QString m_socketPath;
    int m_listenFd = -1;
    int m_clientFd = -1;
    QSocketNotifier *m_acceptNotifier = nullptr;
    QSocketNotifier *m_clientNotifier = nullptr;
    QByteArray m_readBuffer;

    QString m_shmPath;
    void *m_shm = nullptr;
    size_t m_shmSize = 0;
    quint64 m_lastSeq = 0;

    QProcess m_engine;

    QPointer<ImageItem> m_item;
    QSizeF m_logicalSize;

    double m_scale = 1.0;
    double m_sentScale = -1.0;
    bool m_hidden = false;
    bool m_suspended = false;
    bool m_yielded = true;
    bool m_connected = false;
    bool m_shuttingDown = false;
};

}
