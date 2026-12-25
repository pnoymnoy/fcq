// Is the user away: no input anywhere. Wayland: ext-idle-notify v1 (a playing video counts as
// activity). X11: screen saver extension. Windows: last input. None on GNOME's Wayland or macOS.
#pragma once

#include <QtCore/QObject>

class QTimer;
struct ext_idle_notification_v1;

class IdleWatch : public QObject {
    Q_OBJECT
    Q_PROPERTY(int minutes READ minutes WRITE setMinutes NOTIFY minutesChanged)
    Q_PROPERTY(bool idle READ idle NOTIFY idleChanged)

public:
    explicit IdleWatch(QObject* parent = nullptr);
    ~IdleWatch() override;
    int minutes() const { return m_minutes; }
    void setMinutes(int minutes);
    bool idle() const { return m_idle; }

signals:
    void minutesChanged();
    void idleChanged();

private:
    void setIdle(bool idle);
    void poll();
    int m_minutes = 0;
    bool m_idle = false;
    ext_idle_notification_v1* m_notification = nullptr;
    QTimer* m_poll;
};

bool fcq_idle_supported();
void fcq_register_idle();
