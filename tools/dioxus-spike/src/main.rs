use dioxus::prelude::*;

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    let status = use_signal(String::new);
    rsx! {
        div {
            h1 { "Dioxus Spike" }
            p { "status: {status}" }
        }
    }
}
