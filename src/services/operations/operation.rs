use iced::task::Sipper;

pub trait Operation {
    type Output;
    type Progress;

    fn into_sipper(self) -> impl Sipper<Self::Output, Self::Progress>;
}
