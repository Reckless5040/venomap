use crate::app::{App, Message};
use crate::keypad::{self, Keypad};
use crate::mouse::{self, MouseDrawing};
use crate::theme;
use crate::v2_pro::{self, V2ProDrawing};
use crate::view::widgets::{card_container, tab_strip};
use iced::widget::{column, container, text};
use iced::{Element, Length};
use opensynapse_core::types::DeviceModel;

pub fn keys_tab(app: &App) -> Element<'_, Message> {
    let (pad, hint) = if app.shows_mouse() {
        let drawing = mouse::widget(MouseDrawing {
            bindings: app.bindings.clone(),
            selected: app.selected_key,
            hovered: app.hovered_key,
            faded: app.keypad_faded(),
        });
        (drawing, theme::MOUSE_HINT)
    } else if app.shown_model() == Some(DeviceModel::V2Pro) {
        let drawing = v2_pro::widget(V2ProDrawing {
            bindings: app.bindings.clone(),
            selected: app.selected_key,
            hovered: app.hovered_key,
            faded: app.keypad_faded(),
        });
        (drawing, theme::KEYPAD_HINT)
    } else {
        let pad = keypad::widget(Keypad {
            model: app.model,
            bindings: app.bindings.clone(),
            selected: app.selected_key,
            faded: app.keypad_faded(),
            hovered: app.hovered_key,
        });
        (pad, theme::KEYPAD_HINT)
    };

    container(
        column![
            pad,
            text(hint)
                .size(theme::TEXT_SMALL)
                .color(theme::COLOR_TEXT_FAINT),
        ]
        .spacing(theme::SPACE_MD)
        .padding(theme::SPACE_XL)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(card_container)
    .into()
}

/// The centre column: the tab strip above whichever tab is showing.
pub fn center_panel(app: &App) -> Element<'_, Message> {
    let tab = app.shown_tab();
    let body: Element<'_, Message> = match tab {
        crate::app::Tab::Keys => keys_tab(app),
        crate::app::Tab::Performance => crate::view::performance_tab::performance_tab(app),
        crate::app::Tab::Lighting => crate::view::lighting_tab::lighting_tab(app),
    };
    column![tab_strip(tab, app.tabs()), body]
        .spacing(theme::SPACE_MD)
        .padding(theme::SPACE_LG)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
