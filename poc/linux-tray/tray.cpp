#include <KStatusNotifierItem>

#include <QAction>
#include <QApplication>
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QIcon>
#include <QMenu>
#include <QProcess>
#include <QStandardPaths>
#include <QString>

namespace
{
const QString kEffectName = QStringLiteral("fluctuscursor");
const QString kKWinService = QStringLiteral("org.kde.KWin");
const QString kEffectsPath = QStringLiteral("/Effects");
const QString kEffectsInterface = QStringLiteral("org.kde.kwin.Effects");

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
    return reply.type() == QDBusMessage::ReplyMessage;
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

    const QString icon = iconPath();

    KStatusNotifierItem item(QStringLiteral("fluctus-cursor-tray"));
    item.setCategory(KStatusNotifierItem::ApplicationStatus);
    item.setTitle(QStringLiteral("Filide Fluctus Cursor"));
    if (!icon.isEmpty()) {
        item.setIconByPixmap(QIcon(icon));
        item.setToolTip(QIcon(icon), QStringLiteral("Filide Fluctus Cursor"),
                        QStringLiteral("左键打开设置，右键打开菜单"));
    } else {
        item.setIconByName(QStringLiteral("input-mouse"));
    }

    item.setStandardActionsEnabled(false);

    // KStatusNotifierItem takes ownership of the context menu and deletes it in its destructor.
    auto *menu = new QMenu();
    QAction *openAction = menu->addAction(QStringLiteral("打开设置"));
    QAction *toggleAction = menu->addAction(QStringLiteral("暂停动态光标"));
    QAction *autostartAction = menu->addAction(QStringLiteral("开机自动启动托盘"));
    autostartAction->setCheckable(true);
    autostartAction->setChecked(QFileInfo::exists(autostartPath()));
    menu->addSeparator();
    QAction *quitAction = menu->addAction(QStringLiteral("退出并还原光标"));

    const auto refreshToggle = [toggleAction]() {
        const bool connected = QDBusConnection::sessionBus().isConnected();
        toggleAction->setEnabled(connected);
        if (!connected) {
            toggleAction->setText(QStringLiteral("KWin 不可用"));
            return;
        }
        toggleAction->setText(isEffectLoaded()
                                  ? QStringLiteral("暂停动态光标（恢复原生光标）")
                                  : QStringLiteral("恢复动态光标"));
    };
    QObject::connect(menu, &QMenu::aboutToShow, &app, refreshToggle);
    refreshToggle();

    QObject::connect(openAction, &QAction::triggered, &app, [&item]() {
        const QString binary = settingsBinary();
        if (binary.isEmpty()) {
            item.showMessage(QStringLiteral("Filide Fluctus Cursor"),
                             QStringLiteral("找不到设置程序 Filide-Fluctus-Cursor"),
                             QStringLiteral("dialog-information"));
            return;
        }
        QProcess::startDetached(binary, {QStringLiteral("--gui")});
    });

    QObject::connect(toggleAction, &QAction::triggered, &app, [&item, refreshToggle]() {
        const bool loaded = isEffectLoaded();
        if (!setEffectLoaded(!loaded)) {
            item.showMessage(QStringLiteral("Filide Fluctus Cursor"),
                             QStringLiteral("无法切换动态光标：请确认 KWin 效果 fluctuscursor 已安装"),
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

    return app.exec();
}
