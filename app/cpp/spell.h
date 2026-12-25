#pragma once

#include <QtCore/QObject>
#include <QtCore/QVariantList>

class Spell : public QObject {
    Q_OBJECT

public:
    using QObject::QObject;
    Q_INVOKABLE QVariantList languages() const;
    Q_INVOKABLE QString defaultLanguage() const;
    Q_INVOKABLE QStringList suggestions(const QString& word) const;
    Q_INVOKABLE void add(const QString& word);
    Q_INVOKABLE void ignore(const QString& word);
    static bool misspelled(const QString& language, const QString& word);
};

void fcq_register_spell();
