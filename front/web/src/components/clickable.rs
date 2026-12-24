use yew::prelude::*;

/// True when a keyboard event should activate a clickable row or card.
pub fn is_activate_key(event: &KeyboardEvent) -> bool {
    matches!(event.key().as_str(), "Enter" | " ")
}

/// Keyboard handler that activates the same action as a click.
pub fn on_activate_keydown(activate: Callback<()>) -> Callback<KeyboardEvent> {
    Callback::from(move |event: KeyboardEvent| {
        if is_activate_key(&event) {
            event.prevent_default();
            activate.emit(());
        }
    })
}
