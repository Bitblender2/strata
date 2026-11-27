mod button;
mod checkbox;
mod context_menu;
mod dropdown;
mod list_item;
mod modal;
mod resize_handle;
mod section_header;
mod segmented_control;
mod status_bar;
mod tabs;
mod text_input;
mod toast;
mod tree_item;

pub use button::{Button, ButtonVariant};
pub use checkbox::Checkbox;
pub use context_menu::{ContextMenu, ContextMenuEntry};
pub use dropdown::{Dropdown, DropdownEvent, dropdown};
pub use list_item::ListItem;
pub use modal::Modal;
pub use resize_handle::ResizeHandle;
pub use section_header::SectionHeader;
pub use segmented_control::SegmentedControl;
pub use status_bar::{StatusBar, StatusDot};
pub use tabs::{Tab, TabBar};
pub use text_input::{TextInput, TextInputEvent};
pub use toast::{Toast, ToastKind, ToastStack};
pub use tree_item::TreeItem;

pub type ClickHandler = Box<dyn Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static>;

pub fn init(cx: &mut gpui::App) {
    text_input::bind_keys(cx);
}
