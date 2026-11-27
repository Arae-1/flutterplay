//! What the three list models of a group share: `GroupMembersModel`, `GroupQueueModel`, and `GroupSuggestionsModel`. Each model has its own
//! file, because a file of cxx-qt holds one bridge.
//!
//! Each model takes the state of the group (`Update::Group`) from the dispatcher. Like the C++ class, a model resets when what its roles
//! show changed. The rules are in `flutterplay_desktop_logic::group_models`.

use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QString, QVariant};
use flutterplay_core::{GroupState, Update};
use flutterplay_desktop_logic::dispatcher::Delta;
use flutterplay_desktop_logic::group_models::{Value, role_names};

/// The newest state of the group. The state that came last replaces the earlier one.
pub struct Newest(pub Box<GroupState>);

impl Delta for Newest {
    fn merge(&mut self, newer: Self) {
        self.0 = newer.0;
    }
}

/// The filter of the subscription: the state of the group.
pub fn state_of(update: &Update) -> Option<Newest> {
    match update {
        Update::Group(state) => Some(Newest(Box::new(state.clone()))),
        _ => None,
    }
}

pub fn variant_of(value: Option<Value<'_>>) -> QVariant {
    match value {
        Some(Value::Text(text)) => QVariant::from(&QString::from(text)),
        Some(Value::Member(number)) => QVariant::from(&number),
        Some(Value::Id(number)) => QVariant::from(&number),
        Some(Value::Long(number)) => QVariant::from(&number),
        Some(Value::Bool(flag)) => QVariant::from(&flag),
        None => QVariant::default(),
    }
}

pub fn names_of(roles: &'static [&'static str]) -> QHash<QHashPair_i32_QByteArray> {
    let mut names = QHash::<QHashPair_i32_QByteArray>::default();
    for (number, name) in role_names(roles) {
        names.insert(number, QByteArray::from(name));
    }
    names
}

pub fn count_of(len: usize) -> i32 {
    i32::try_from(len).unwrap_or(i32::MAX)
}
