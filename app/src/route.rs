use dioxus::prelude::*;

use crate::{
    exercises::ExerciseEditor as Exercises,
    views::{Layout, Monitor, Recording, Recordings, Settings},
};
use uuid::Uuid;

/// Routes rendered inside the shared desktop layout.
#[derive(Debug, Clone, Routable, PartialEq)]
#[rustfmt::skip]
pub enum Route {
    #[layout(Layout)]
        #[route("/")]
        Monitor {},

        #[redirect("/analyze", || Route::Recordings {})]
        #[route("/recordings")]
        Recordings {},

        #[route("/recordings/:session_id")]
        Recording { session_id: Uuid },

        #[route("/exercises")]
        Exercises {},

        #[route("/settings")]
        Settings {},
}
