// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QAbstractItemModel>
#include <QJsonArray>
#include <QJsonObject>
#include <QMetaMethod>
#include <QMetaObject>
#include <QMetaProperty>

#include <algorithm>

namespace Araeplay::Testing
{
/// Describe what QML sees of a type: its own properties, signals and methods (the members of the base classes are not part of it).
/// The text is the contract of the type. A port of the type to another language shall give the same text.
inline QJsonObject dumpContract(const QMetaObject &type)
{
    QJsonArray properties;
    for (int i = type.propertyOffset(); i < type.propertyCount(); ++i) {
        const QMetaProperty property = type.property(i);
        properties.append(QJsonObject{
            {QStringLiteral("name"), QString::fromLatin1(property.name())},
            {QStringLiteral("type"), QString::fromLatin1(property.typeName())},
            {QStringLiteral("writable"), property.isWritable()},
            {QStringLiteral("notify"), property.hasNotifySignal() ? QString::fromLatin1(property.notifySignal().methodSignature()) : QString()},
        });
    }
    QJsonArray signalList;
    QJsonArray methods;
    for (int i = type.methodOffset(); i < type.methodCount(); ++i) {
        const QMetaMethod method = type.method(i);
        if (method.access() != QMetaMethod::Public) {
            continue;
        }
        QJsonObject entry{
            {QStringLiteral("signature"), QString::fromLatin1(method.methodSignature())},
            {QStringLiteral("returns"), QString::fromLatin1(method.typeName())},
        };
        (method.methodType() == QMetaMethod::Signal ? signalList : methods).append(entry);
    }
    const auto bySignature = [](const QJsonValue &a, const QJsonValue &b) {
        return a.toObject().value(QLatin1String("signature")).toString() < b.toObject().value(QLatin1String("signature")).toString();
    };
    const auto sorted = [&](const QJsonArray &array) {
        QList<QJsonValue> values(array.begin(), array.end());
        std::sort(values.begin(), values.end(), bySignature);
        QJsonArray result;
        for (const QJsonValue &value : std::as_const(values)) {
            result.append(value);
        }
        return result;
    };
    return QJsonObject{
        {QStringLiteral("properties"), properties},
        {QStringLiteral("signals"), sorted(signalList)},
        {QStringLiteral("methods"), sorted(methods)},
    };
}

/// The role names of a model with their numbers.
inline QJsonObject dumpRoles(const QAbstractItemModel &model)
{
    QJsonObject roles;
    const QHash<int, QByteArray> names = model.roleNames();
    for (auto it = names.cbegin(); it != names.cend(); ++it) {
        roles.insert(QString::fromLatin1(it.value()), it.key());
    }
    return roles;
}
} // namespace Araeplay::Testing
