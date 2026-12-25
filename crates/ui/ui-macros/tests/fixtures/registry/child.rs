#![cfg(not(target_os = "android"))]

#[story(Widget)]
fn view() {}

#[trial]
fn changes() {}
#[path = "other.rs"]
mod other;

#[path = "."]
mod inline_alias {
    mod nested;
}
