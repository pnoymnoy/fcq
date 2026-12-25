// Qt's QSystemTrayIcon for the icon (Qt.labs.platform's messages can't carry an image). On Linux
// notifications go straight to the desktop's service: Qt's tray sends them low urgency with its own
// timeout, so they left sooner than other clients'.
#pragma once

#include <QtCore/QObject>
#include <QtCore/QSet>
#include <QtCore/QString>

class QImage;
class QMenu;
class QSystemTrayIcon;

class Tray : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString tooltip READ tooltip WRITE setTooltip)
    Q_PROPERTY(bool available READ available CONSTANT)

public:
    explicit Tray(QObject* parent = nullptr);
    QString tooltip() const;
    bool available() const;
    static Tray* current() { return s_current; }
    void setTooltip(const QString& tip);
    Q_INVOKABLE void showMessage(const QString& title, const QString& body, const QString& avatar);

signals:
    void activated();
    void messageClicked();
    void showRequested();
    void quitRequested();

private slots:
    void activationToken(uint id, const QString& token);
    void actionInvoked(uint id, const QString& action);
    void notificationClosed(uint id, uint reason);

private:
    void notify(const QString& title, const QString& body, const QImage& image);
    inline static Tray* s_current = nullptr;
    QSystemTrayIcon* m_tray;
    QSet<uint> m_shown;
    QMenu* m_menu;
};

void fcq_register_tray();
