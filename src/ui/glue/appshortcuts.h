// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <KSharedConfig>

#include <QAbstractListModel>
#include <QList>
#include <QString>
#include <QVariantList>

namespace Araeplay
{
/// The configurable shortcuts inside the application windows.
///
/// The object stores each changed shortcut in the group "Shortcuts" of the configuration file.
/// When a stored shortcut matches its default value, the object removes its entry from the configuration file.
/// When a new shortcut matches another action, the object clears the shortcut of that other action.
class AppShortcuts : public QAbstractListModel
{
    Q_OBJECT
    Q_PROPERTY(QVariantList entries READ entries NOTIFY entriesChanged)
    Q_PROPERTY(QString back READ back NOTIFY shortcutsChanged)
    Q_PROPERTY(QString home READ home NOTIFY shortcutsChanged)
    Q_PROPERTY(QString settings READ settings NOTIFY shortcutsChanged)
    Q_PROPERTY(QString sidePanel READ sidePanel NOTIFY shortcutsChanged)
    Q_PROPERTY(QString refresh READ refresh NOTIFY shortcutsChanged)
    Q_PROPERTY(QString focusSearch READ focusSearch NOTIFY shortcutsChanged)
    Q_PROPERTY(QString playPause READ playPause NOTIFY shortcutsChanged)
    Q_PROPERTY(QString next READ next NOTIFY shortcutsChanged)
    Q_PROPERTY(QString previous READ previous NOTIFY shortcutsChanged)
    Q_PROPERTY(QString stop READ stop NOTIFY shortcutsChanged)
    Q_PROPERTY(QString volumeUp READ volumeUp NOTIFY shortcutsChanged)
    Q_PROPERTY(QString volumeDown READ volumeDown NOTIFY shortcutsChanged)
    Q_PROPERTY(QString speedUp READ speedUp NOTIFY shortcutsChanged)
    Q_PROPERTY(QString speedDown READ speedDown NOTIFY shortcutsChanged)
    Q_PROPERTY(QString miniPlayer READ miniPlayer NOTIFY shortcutsChanged)
    Q_PROPERTY(QString sleepTimer READ sleepTimer NOTIFY shortcutsChanged)

public:
    enum Role {
        IdRole = Qt::UserRole + 1,
        LabelRole,
        SequenceRole,
        DefaultSequenceRole,
        IsDefaultRole,
    };

    /// Store shortcuts in the group "Shortcuts" of config.
    explicit AppShortcuts(KSharedConfig::Ptr config, QObject *parent = nullptr);
    ~AppShortcuts() override;

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    QVariantList entries() const;

    QString back() const { return sequence(QStringLiteral("back")); }
    QString home() const { return sequence(QStringLiteral("home")); }
    QString settings() const { return sequence(QStringLiteral("settings")); }
    QString sidePanel() const { return sequence(QStringLiteral("sidePanel")); }
    QString refresh() const { return sequence(QStringLiteral("refresh")); }
    QString focusSearch() const { return sequence(QStringLiteral("focusSearch")); }
    QString playPause() const { return sequence(QStringLiteral("playPause")); }
    QString next() const { return sequence(QStringLiteral("next")); }
    QString previous() const { return sequence(QStringLiteral("previous")); }
    QString stop() const { return sequence(QStringLiteral("stop")); }
    QString volumeUp() const { return sequence(QStringLiteral("volumeUp")); }
    QString volumeDown() const { return sequence(QStringLiteral("volumeDown")); }
    QString speedUp() const { return sequence(QStringLiteral("speedUp")); }
    QString speedDown() const { return sequence(QStringLiteral("speedDown")); }
    QString miniPlayer() const { return sequence(QStringLiteral("miniPlayer")); }
    QString sleepTimer() const { return sequence(QStringLiteral("sleepTimer")); }

    /// Return the active portable key sequence for id, or an empty string.
    Q_INVOKABLE QString sequence(const QString &id) const;
    /// Return the default portable key sequence for id, or an empty string.
    Q_INVOKABLE QString defaultSequence(const QString &id) const;

    /// Set the shortcut for id to sequence. Clear any conflicting action and return true when a conflict was cleared.
    Q_INVOKABLE bool setShortcut(const QString &id, const QString &sequence);
    /// Set the shortcut for id back to its default value.
    Q_INVOKABLE void resetShortcut(const QString &id);
    /// Set all shortcuts back to their default values.
    Q_INVOKABLE void resetAll();

    /// Convert a Qt key and modifier mask to a portable key sequence string. Return an empty string for bare modifier keys.
    Q_INVOKABLE static QString keySequenceFromEvent(int key, int modifiers);

Q_SIGNALS:
    void shortcutsChanged();
    void entriesChanged();

private:
    struct Entry {
        QString id;
        QString label;
        QString defaultSequence;
        QString sequence;
    };

    int indexOf(const QString &id) const;
    void writeEntry(const Entry &entry);
    static QString normalizeSequence(const QString &sequence);

    KSharedConfig::Ptr m_config;
    QList<Entry> m_entries;
};
} // namespace Araeplay
