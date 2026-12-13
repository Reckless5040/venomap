use crate::app::{App, Message, Phase};
use crate::theme;
use crate::view::widgets::{
    app_menu_button, dot, hairline_color, header_container, quiet_button, selected_effect_button,
};
use crate::view::window_icon::{self, WindowGlyph};
use iced::widget::{button, container, row, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme};

fn logo<'a>() -> Element<'a, Message> {
    container(
        text(theme::LOGO_GLYPH)
            .size(theme::TEXT_BODY)
            .color(Color::WHITE),
    )
    .width(Length::Fixed(theme::LOGO_SIZE))
    .height(Length::Fixed(theme::LOGO_SIZE))
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .style(|_theme: &Theme| container::Style {
        background: Some(Background::Color(theme::COLOR_ACCENT)),
        border: Border {
            color: Color::TRANSPARENT,
            width: theme::BORDER_NONE,
            radius: theme::RADIUS_CONTROL.into(),
        },
        ..container::Style::default()
    })
    .into()
}

fn device_pill(app: &App) -> Element<'_, Message> {
    let live = app.device_present && app.model.is_some();
    container(
        row![
            dot(hairline_color(live)),
            text(app.device_pill_text())
                .size(theme::TEXT_SMALL)
                .color(theme::COLOR_TEXT_DIM),
        ]
        .spacing(theme::SPACE_SM)
        .align_y(Alignment::Center),
    )
    .padding([theme::SPACE_XS, theme::SPACE_MD])
    .style(|_theme: &Theme| container::Style {
        background: Some(Background::Color(theme::COLOR_RAISED)),
        border: Border {
            color: theme::COLOR_LINE,
            width: theme::BORDER_HAIRLINE,
            radius: theme::RADIUS_PILL.into(),
        },
        ..container::Style::default()
    })
    .into()
}

/// The devices to offer: every connected one, and the shown one even while
/// it is unplugged.
pub fn picker_rows(app: &App) -> Vec<&crate::app::DeviceRow> {
    app.devices
        .iter()
        .filter(|row| row.present || Some(row.model) == app.device)
        .collect()
}

/// One pill per connected device. With one device it is the plain status
/// pill; with more, the pills switch the window between them.
fn device_picker(app: &App) -> Element<'_, Message> {
    let rows = picker_rows(app);
    if rows.len() < 2 {
        return device_pill(app);
    }
    let mut line = row![].spacing(theme::SPACE_XS).align_y(Alignment::Center);
    for device in rows {
        let shown = Some(device.model) == app.device;
        let pill = row![
            dot(hairline_color(device.present)),
            text(device.name.clone())
                .size(theme::TEXT_SMALL)
                .color(if shown {
                    theme::COLOR_TEXT
                } else {
                    theme::COLOR_TEXT_DIM
                }),
        ]
        .spacing(theme::SPACE_SM)
        .align_y(Alignment::Center);
        line = line.push(
            button(pill)
                .padding([theme::SPACE_XS, theme::SPACE_MD])
                .on_press(Message::SelectDevice(device.model))
                .style(if shown {
                    selected_effect_button
                } else {
                    quiet_button
                }),
        );
    }
    line.into()
}

pub fn header_bar(app: &App) -> Element<'_, Message> {
    // The desktop's frame is the title bar and does the window controls;
    // this band carries the app's name, the device picker and the menu.
    let identity = container(
        row![
            logo(),
            text(theme::APP_TITLE).size(theme::TEXT_HEADING),
            device_picker(app),
        ]
        .spacing(theme::SPACE_MD)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_y(Alignment::Center);

    let menu_button = button(
        container(window_icon::glyph(WindowGlyph::Menu, theme::COLOR_TEXT_DIM))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(window_icon::CONTROL_SIZE))
    .height(Length::Fixed(window_icon::CONTROL_SIZE))
    .padding(0)
    .on_press(Message::ToggleMenu)
    .style(if app.menu_open {
        quiet_button
    } else {
        app_menu_button
    });

    container(
        row![identity, menu_button]
            .spacing(theme::SPACE_SM)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(theme::HEADER_HEIGHT))
    .padding([0.0, theme::SPACE_MD])
    .style(header_container)
    .into()
}

/// True while the daemon is up. The header dot and the status dot share it.
pub fn session_is_live(app: &App) -> bool {
    app.phase == Phase::Running
}
