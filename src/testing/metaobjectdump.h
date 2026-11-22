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
/// The bare name of an enum in the contract. A Rust object gives its enums as global C++ aliases, so the name of a Rust enum is unique in C++:
/// the name of the object in front of the bare name ("SessionState" for the enum "State" of "Session"). The contract has the bare name
/// ("State"), as the C++ class has. "owner" is the name of the class that holds the enum, with or without its namespaces.
inline QString bareEnumName(const QString &name, const QString &owner)
{
    const QString ownerName = owner.mid(owner.lastIndexOf(QLatin1String("::")) < 0 ? 0 : owner.lastIndexOf(QLatin1String("::")) + 2);
    if (!ownerName.isEmpty() && name.size() > ownerName.size() && name.startsWith(ownerName)) {
        return name.mid(ownerName.size());
    }
    return name;
}

/// The name of a type in the contract. A type of the engine has the name of its meta type. An enum has its bare name ("State"), not its
/// qualified name ("Araeplay::Session::State") and not the unique name of a Rust enum (see bareEnumName).
inline QString contractTypeName(const QMetaType &type)
{
    QString name = QString::fromLatin1(type.name());
    // A Rust object that has a C++ class of the same name until the cutover ends is in the namespace Araeplay::Rust (for example
    // Araeplay::Rust::OfflineMode). The contract names it as the C++ class: Araeplay::OfflineMode.
    name.replace(QLatin1String("Araeplay::Rust::"), QLatin1String("Araeplay::"));
    // The Rust Backend takes the place of the C++ Session. A page gives its object the session, so a property of the type of the session
    // has the type Araeplay::Backend in rust mode. The contract (Session.json) names it as the session.
    name.replace(QLatin1String("Araeplay::Backend*"), QLatin1String("Araeplay::Session*"));
    // Rust gives 64-bit numbers as std::int64_t (Qt name "long" on this platform). C++ gives qint64 ("qlonglong"). It is the same type.
    if (name == QLatin1String("long")) {
        name = QStringLiteral("qlonglong");
    } else if (name == QLatin1String("unsigned long") || name == QLatin1String("ulong")) {
        name = QStringLiteral("qulonglong");
    }
    if (type.flags().testFlag(QMetaType::IsEnumeration)) {
        const qsizetype scope = name.lastIndexOf(QLatin1String("::"));
        if (scope >= 0) {
            name = bareEnumName(name.mid(scope + 2), name.left(scope));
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

inline QJsonObject enumObject(const QMetaEnum &metaEnum)
{
    QJsonObject keys;
    for (int key = 0; key < metaEnum.keyCount(); ++key) {
        keys.insert(QString::fromLatin1(metaEnum.key(key)), metaEnum.value(key));
    }
    return QJsonObject{
        {QStringLiteral("flag"), metaEnum.isFlag()},
        {QStringLiteral("scoped"), metaEnum.isScoped()},
        {QStringLiteral("keys"), keys},
    };
}

/// The enums of the type (not of its base classes): the bare name, the flags, and the keys with their values.
/// "extension" is the extension class of the registration (QML_EXTENDED), or null. A Rust object has unique enum names in C++, and its extension
/// class gives QML the bare name (src/ui/autotests/probe/probetypes.h). The enum of the extension is the enum that QML sees. When the Rust
/// enum of the same bare name has other keys or values, the dump lists it too, as "<name> (object)", so that the comparison with the C++ class fails.
inline QJsonArray dumpEnums(const QMetaObject &type, const QMetaObject *extension = nullptr)
{
    QJsonArray enums;
    const auto add = [&enums](const QString &name, const QMetaEnum &metaEnum) {
        QJsonObject entry = enumObject(metaEnum);
        entry.insert(QStringLiteral("name"), name);
        enums.append(entry);
    };
    QHash<QString, QJsonObject> fromExtension;
    if (extension) {
        for (int i = extension->enumeratorOffset(); i < extension->enumeratorCount(); ++i) {
            const QMetaEnum metaEnum = extension->enumerator(i);
            fromExtension.insert(QString::fromLatin1(metaEnum.name()), enumObject(metaEnum));
            add(QString::fromLatin1(metaEnum.name()), metaEnum);
        }
    }
    for (int i = type.enumeratorOffset(); i < type.enumeratorCount(); ++i) {
        const QMetaEnum metaEnum = type.enumerator(i);
        const QString name = bareEnumName(QString::fromLatin1(metaEnum.name()), QString::fromLatin1(type.className()));
        const auto shown = fromExtension.constFind(name);
        if (shown == fromExtension.cend()) {
            add(name, metaEnum);
        } else if (shown->value(QLatin1String("keys")) != enumObject(metaEnum).value(QLatin1String("keys"))) {
            add(name + QLatin1String(" (object)"), metaEnum);
        }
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
        // The foreign class is the C++ class behind the name. It is not part of what QML sees. The extension class is the shim that gives
        // QML the bare name of an enum of a Rust object (src/ui/shim/enums.h). The enums of the shim are part of the contract (dumpEnums).
        if (name.startsWith(QLatin1String("QML.")) && name != QLatin1String("QML.Foreign") && name != QLatin1String("QML.Extended")) {
            info.insert(name, QString::fromLatin1(entry.value()));
        }
    }
    return info;
}

/// Describe what QML sees of a type: its own properties, signals, methods and enums (and the enums of its extension class) (the members of the base classes are not part of it).
/// The text is the contract of the type. A port of the type to another language shall give the same text.
inline QJsonObject dumpContract(const QMetaObject &type, const QMetaObject *extension = nullptr)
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
        {QStringLiteral("enums"), dumpEnums(type, extension)},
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
/// The rules of a Rust contract file (`<Type>.rust-omit.json`). The file has two lists. "omit" holds the members that the C++ contract
/// has and the Rust object does not have. "add" holds the members that the Rust object has and the C++ contract does not have. Each entry
/// has a kind ("property", "signal", "method", or "enum"), a name, and a reason. An entry that breaks a rule is an error:
/// an omitted member that the Rust object has, an added member that the Rust object does not have, a member that is in neither
/// contract, an unknown kind, or an entry without a reason.

/// The list of a contract that holds the members of a kind. Empty for an unknown kind.
inline QString contractListOf(const QString &kind)
{
    if (kind == QLatin1String("property")) {
        return QStringLiteral("properties");
    }
    if (kind == QLatin1String("signal")) {
        return QStringLiteral("signals");
    }
    if (kind == QLatin1String("method")) {
        return QStringLiteral("methods");
    }
    if (kind == QLatin1String("enum")) {
        return QStringLiteral("enums");
    }
    return {};
}

/// The name of a member of a contract. A signal and a method are named by their signature without the arguments.
inline QString contractMemberName(const QJsonObject &item, const QString &kind)
{
    if (kind == QLatin1String("property") || kind == QLatin1String("enum")) {
        return item.value(QStringLiteral("name")).toString();
    }
    return item.value(QStringLiteral("signature")).toString().section(QLatin1Char('('), 0, 0);
}

/// True when the contract has a member of the kind and the name.
inline bool hasContractMember(const QJsonObject &contract, const QString &kind, const QString &name)
{
    for (const QJsonValue &item : contract.value(contractListOf(kind)).toArray()) {
        if (contractMemberName(item.toObject(), kind) == name) {
            return true;
        }
    }
    return false;
}

/// The contract without the members of the kind and the name.
inline QJsonObject withoutContractMember(const QJsonObject &contract, const QString &kind, const QString &name)
{
    QJsonObject result = contract;
    QJsonArray kept;
    for (const QJsonValue &item : contract.value(contractListOf(kind)).toArray()) {
        if (contractMemberName(item.toObject(), kind) != name) {
            kept.append(item);
        }
    }
    result.insert(contractListOf(kind), kept);
    return result;
}

/// Check the rules of the omit and add lists against the C++ contract and the Rust contract. Returns the first problem as text, or an empty
/// text when the rules hold. On success, "cppOut" is the C++ contract without the omitted members, and "rustOut" is the Rust contract
/// without the added members. The two outputs are the contracts that a test compares.
inline QString checkRustDelta(const QJsonObject &cpp, const QJsonObject &rust, const QJsonObject &delta, QJsonObject *cppOut, QJsonObject *rustOut)
{
    QJsonObject cppResult = cpp;
    QJsonObject rustResult = rust;
    const auto entries = [&delta](const QString &list) {
        return delta.value(list).toArray();
    };
    for (const QString list : {QStringLiteral("omit"), QStringLiteral("add")}) {
        for (const QJsonValue &value : entries(list)) {
            const QJsonObject entry = value.toObject();
            const QString kind = entry.value(QStringLiteral("kind")).toString();
            const QString name = entry.value(QStringLiteral("name")).toString();
            const QString where = list + QLatin1String(": ") + kind + QLatin1Char(' ') + name;
            if (contractListOf(kind).isEmpty()) {
                return where + QStringLiteral(": unknown kind");
            }
            if (name.isEmpty()) {
                return where + QStringLiteral(": no name");
            }
            if (entry.value(QStringLiteral("reason")).toString().trimmed().isEmpty()) {
                return where + QStringLiteral(": no reason");
            }
            if (list == QLatin1String("omit")) {
                if (!hasContractMember(cpp, kind, name)) {
                    return where + QStringLiteral(": not in the C++ contract (missing from both)");
                }
                if (hasContractMember(rust, kind, name)) {
                    return where + QStringLiteral(": the Rust object has it");
                }
                cppResult = withoutContractMember(cppResult, kind, name);
            } else {
                if (!hasContractMember(rust, kind, name)) {
                    return where + QStringLiteral(": the Rust object does not have it (missing from both)");
                }
                if (hasContractMember(cpp, kind, name)) {
                    return where + QStringLiteral(": the C++ contract has it");
                }
                rustResult = withoutContractMember(rustResult, kind, name);
            }
        }
    }
    if (cppOut) {
        *cppOut = cppResult;
    }
    if (rustOut) {
        *rustOut = rustResult;
    }
    return {};
}
} // namespace Araeplay::Testing
