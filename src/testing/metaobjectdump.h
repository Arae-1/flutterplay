// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include <QAbstractItemModel>
#include <QJsonArray>
#include <QJsonObject>
#include <QMetaEnum>
#include <QMetaMethod>
#include <QMetaObject>
#include <QMetaProperty>

#include <algorithm>

namespace Araeplay::Testing
{
/// The name of a type in the contract. A type of the engine has the name of its meta type. An enum has its bare name ("State"), not its
/// qualified name ("Araeplay::Session::State"): a Rust object gives the enum as a global alias, and a bare name is the same in both.
inline QString contractTypeName(const QMetaType &type)
{
    QString name = QString::fromLatin1(type.name());
    if (type.flags().testFlag(QMetaType::IsEnumeration)) {
        const qsizetype scope = name.lastIndexOf(QLatin1String("::"));
        if (scope >= 0) {
            name = name.mid(scope + 2);
        }
    }
    return name;
}

inline QJsonArray sortedByName(const QJsonArray &array)
{
    QList<QJsonValue> values(array.begin(), array.end());
    std::sort(values.begin(), values.end(), [](const QJsonValue &a, const QJsonValue &b) {
        return a.toObject().value(QLatin1String("name")).toString() < b.toObject().value(QLatin1String("name")).toString();
    });
    QJsonArray result;
    for (const QJsonValue &value : std::as_const(values)) {
        result.append(value);
    }
    return result;
}

/// The enums of the type (not of its base classes): the name, the flags, and the keys with their values.
inline QJsonArray dumpEnums(const QMetaObject &type)
{
    QJsonArray enums;
    for (int i = type.enumeratorOffset(); i < type.enumeratorCount(); ++i) {
        const QMetaEnum metaEnum = type.enumerator(i);
        QJsonObject keys;
        for (int key = 0; key < metaEnum.keyCount(); ++key) {
            keys.insert(QString::fromLatin1(metaEnum.key(key)), metaEnum.value(key));
        }
        enums.append(QJsonObject{
            {QStringLiteral("name"), QString::fromLatin1(metaEnum.name())},
            {QStringLiteral("flag"), metaEnum.isFlag()},
            {QStringLiteral("scoped"), metaEnum.isScoped()},
            {QStringLiteral("keys"), keys},
        });
    }
    return sortedByName(enums);
}

/// What the registration of a type says to QML: the name, whether the type is a singleton, and whether QML can make it. The text comes from
/// the class info that the macros QML_NAMED_ELEMENT, QML_SINGLETON, QML_UNCREATABLE and the others write. "registration" is the class with the macros.
inline QJsonObject dumpRegistration(const QMetaObject &registration)
{
    QJsonObject info;
    for (int i = registration.classInfoOffset(); i < registration.classInfoCount(); ++i) {
        const QMetaClassInfo entry = registration.classInfo(i);
        const QString name = QString::fromLatin1(entry.name());
        // The foreign class is the C++ class behind the name. It is not part of what QML sees.
        if (name.startsWith(QLatin1String("QML.")) && name != QLatin1String("QML.Foreign")) {
            info.insert(name, QString::fromLatin1(entry.value()));
        }
    }
    return info;
}

/// Describe what QML sees of a type: its own properties, signals, methods and enums (the members of the base classes are not part of it).
/// The text is the contract of the type. A port of the type to another language shall give the same text.
inline QJsonObject dumpContract(const QMetaObject &type)
{
    QJsonArray properties;
    for (int i = type.propertyOffset(); i < type.propertyCount(); ++i) {
        const QMetaProperty property = type.property(i);
        properties.append(QJsonObject{
            {QStringLiteral("name"), QString::fromLatin1(property.name())},
            {QStringLiteral("type"), contractTypeName(property.metaType())},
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
        // The names of the types come from the meta types, so that "int", "std::int32_t", and "::std::int32_t" are one type.
        QStringList parameters;
        for (int parameter = 0; parameter < method.parameterCount(); ++parameter) {
            parameters.append(contractTypeName(method.parameterMetaType(parameter)));
        }
        const QString returnName = contractTypeName(method.returnMetaType());
        QJsonObject entry{
            {QStringLiteral("signature"), QString(QString::fromLatin1(method.name()) + QLatin1Char('(') + parameters.join(QLatin1Char(',')) + QLatin1Char(')'))},
            {QStringLiteral("returns"), returnName.isEmpty() ? QStringLiteral("void") : returnName},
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
        {QStringLiteral("enums"), dumpEnums(type)},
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
