//! The Rust functions of the sort menus. The QObject `SortOptions` is a thin C++ shim (`src/ui/shim/sortoptions.{h,cpp}`): it converts
//! the Qt types and calls these functions. A Rust invokable cannot return the C++ value type `sortSpec` (cxx needs a trivially
//! movable type), so the QObject stays in C++. The rules are in `flutterplay_desktop_logic::sort_options`.

use flutterplay_desktop_logic::sort_options;
use flutterplay_store::SortSpec as StoreSortSpec;

#[cxx_qt::bridge]
mod ffi {
    /// A sort order, as C++ sees it: a field name and a direction. The C++ side converts it to `Flutterplay::SortSpec`.
    #[namespace = "Flutterplay::SortRules"]
    struct SortOrder {
        field: String,
        descending: bool,
    }

    #[namespace = "Flutterplay::SortRules"]
    extern "Rust" {
        /// The fields of the menu of a context. Empty for a name that is not a context.
        fn sort_fields(context: &str) -> Vec<String>;
        /// The key of the text of a field in the menu of a context: the number of `FieldText`, or -1 when the field has no text.
        fn sort_label_key(context: &str, field: &str) -> i32;
        /// The kind of list of a context. Empty for a name that is not a context.
        fn sort_list_name(context: &str) -> String;
        /// The order that a list shows. An empty order for a name that is not a context.
        fn sort_effective(context: &str, saved: SortOrder) -> SortOrder;
    }
}

fn sort_fields(context: &str) -> Vec<String> {
    sort_options::fields(context)
        .into_iter()
        .map(String::from)
        .collect()
}

fn sort_label_key(context: &str, field: &str) -> i32 {
    sort_options::field_text(context, field).map_or(-1, |text| text as i32)
}

fn sort_list_name(context: &str) -> String {
    sort_options::list_name(context).to_string()
}

fn sort_effective(context: &str, saved: ffi::SortOrder) -> ffi::SortOrder {
    let order =
        sort_options::effective(context, &StoreSortSpec::new(saved.field, saved.descending));
    ffi::SortOrder {
        field: order.field,
        descending: order.descending,
    }
}
