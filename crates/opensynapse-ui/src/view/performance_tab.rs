//! DPI stages and polling rate, for a device that has them.

use crate::app::{App, Message, Phase};
use crate::theme;
use crate::view::widgets::{
    card_container, danger_text_button, quiet_button, section_label, selected_effect_button,
};
use iced::widget::{button, column, container, row, text, text_input, Space};
use iced::{Alignment, Element, Length};
use opensynapse_core::constants::MAX_DPI_STAGES;

fn stage_row(app: &App, stage: usize, active: bool, removable: bool) -> Element<'_, Message> {
    let typed = app.dpi_texts.get(stage).cloned().unwrap_or_default();
    let live = app.dpi_now.is_some_and(|(_, now)| now == stage);
    let marker = if active {
        button(text(theme::DPI_STAGE_ACTIVE).size(theme::TEXT_SMALL))
            .padding([theme::SPACE_XS, theme::SPACE_MD])
            .style(selected_effect_button)
    } else {
        button(text(theme::DPI_STAGE_PICK).size(theme::TEXT_SMALL))
            .padding([theme::SPACE_XS, theme::SPACE_MD])
            .on_press(Message::DpiActiveStage(stage))
            .style(quiet_button)
    };
    let mut line = row![
        text(format!("{}", stage + 1))
            .size(theme::TEXT_BODY)
            .color(if live {
                theme::COLOR_ACCENT
            } else {
                theme::COLOR_TEXT_DIM
            })
            .width(Length::Fixed(20.0)),
        text_input("DPI", &typed)
            .size(theme::TEXT_BODY)
            .width(Length::Fixed(120.0))
            .on_input(move |value| Message::DpiText(stage, value)),
        marker,
    ]
    .spacing(theme::SPACE_MD)
    .align_y(Alignment::Center);
    if removable {
        line = line.push(
            button(text("Remove").size(theme::TEXT_SMALL))
                .padding([theme::SPACE_XS, theme::SPACE_MD])
                .on_press(Message::DpiRemoveStage(stage))
                .style(danger_text_button),
        );
    }
    line.into()
}

pub fn performance_tab(app: &App) -> Element<'_, Message> {
    let body: Element<'_, Message> = match (&app.performance, app.phase == Phase::Running) {
        (Some(performance), true) => {
            let removable = performance.dpi_stages.len() > 1;
            let mut stages = column![
                section_label(theme::LABEL_DPI_STAGES),
                text(theme::PERFORMANCE_HINT)
                    .size(theme::TEXT_SMALL)
                    .color(theme::COLOR_TEXT_FAINT),
            ]
            .spacing(theme::SPACE_SM);
            for stage in 0..performance.dpi_stages.len() {
                stages = stages.push(stage_row(
                    app,
                    stage,
                    stage == performance.active_stage,
                    removable,
                ));
            }
            if performance.dpi_stages.len() < MAX_DPI_STAGES {
                stages = stages.push(
                    button(text(theme::DPI_ADD_STAGE).size(theme::TEXT_SMALL))
                        .padding([theme::SPACE_XS, theme::SPACE_MD])
                        .on_press(Message::DpiAddStage)
                        .style(quiet_button),
                );
            }
            let now = match app.dpi_now {
                Some((dpi, stage)) => format!("Now {dpi} DPI, stage {}", stage + 1),
                None => String::new(),
            };
            let mut rates = row![].spacing(theme::SPACE_XS);
            for hz in app.caps().map(|caps| caps.poll_rates).unwrap_or(&[]) {
                let style = if performance.poll_hz == *hz {
                    selected_effect_button
                } else {
                    quiet_button
                };
                rates = rates.push(
                    button(text(format!("{hz} Hz")).size(theme::TEXT_SMALL))
                        .padding([theme::SPACE_XS, theme::SPACE_MD])
                        .on_press(Message::PollRatePick(*hz))
                        .style(style),
                );
            }
            column![
                stages,
                text(now)
                    .size(theme::TEXT_SMALL)
                    .color(theme::COLOR_TEXT_DIM),
                section_label(theme::LABEL_POLL_RATE),
                rates,
            ]
            .spacing(theme::SPACE_LG)
            .into()
        }
        _ => Space::with_height(Length::Fill).into(),
    };
    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(theme::SPACE_XL)
        .style(card_container)
        .into()
}
