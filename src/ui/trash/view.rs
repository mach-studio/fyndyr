use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::ui::navigation::content::navigation_content;
use crate::ui::path::view::folder_contents;
use iced::alignment::Horizontal;
use iced::widget::{column, container};
use iced::{Element, Length, Widget};

pub fn trash_view(model: &Fyndyr) -> Element<'_, Message> {
    let mut content = column![].spacing(4).align_x(Horizontal::Center);

    content = content.push(navigation_content(model));
    content = content.push(
        iced::widget::text(
            if cfg!(target_os = "linux") {
                "Right-click a whole item to Restore it. Copy is also available; per-item deletion is not available yet."
            } else {
                "Trash is read-only here. Copy is available; Restore and per-item deletion are not available yet."
            },
        )
        .size(12)
        .boxed(),
    );
    if cfg!(target_os = "linux") {
        content = content.push(
            iced::widget::text(
                "Home Trash only. Trash on other volumes is not shown or emptied here.",
            )
            .size(12)
            .boxed(),
        );
    }

    content = content.push(folder_contents(model));

    container(content)
        .align_top(Length::Fill)
        .center_x(Length::Fill)
        .boxed()
}
