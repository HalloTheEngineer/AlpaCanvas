//! Shared GTK component primitives.
//!
//! Screens compose these instead of re-implementing labels, cards, metric
//! tiles, notices, buttons, states, lists, dialogs, and form rows. Colour still
//! comes from `crates/theme`; these components only own structure and the
//! shared `ui-*` CSS vocabulary.

mod button;
mod card;
mod dialog;
mod filters;
mod forms;
mod layout;
mod list;
mod search;
mod state;
mod table;
mod tabs;
mod text;

pub(crate) use button::{action_row, button, icon_button, ButtonTone};
pub(crate) use card::{
    badge, card, card_class, card_with_header, empty_state, notice, set_badge_tone,
    set_notice_tone, Tone,
};
pub(crate) use dialog::{
    confirm, error_label as dialog_error, form_actions as dialog_form_actions, form_body,
    settings_body, title as dialog_title, ConfirmSpec,
};
pub(crate) use filters::filter_bar;
pub(crate) use forms::{
    field, settings_row, wrapped_expander, ROW_CLASS, ROW_DETAIL_CLASS, ROW_TITLE_CLASS,
};
pub(crate) use layout::{
    clear, detail_grid, flow, flow_append, flow_class, metric_flow, metric_tiles,
};
pub(crate) use list::{header_row, menu_list, message_row, row, selectable_list};
pub(crate) use search::{search_entry, text_entry};
pub(crate) use state::StateView;
pub(crate) use table::{table_grid, table_list, Cell};
pub(crate) use tabs::segmented;
pub(crate) use text::{label, muted, section, wrapped, wrapped_text, SECTION_CLASS};
