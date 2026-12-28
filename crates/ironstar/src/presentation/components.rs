//! Reusable hypertext component functions.
//!
//! Components are pure functions returning `impl Renderable` for lazy rendering.
//! Each component generates valid HTML with the CSS classes of `web/styles/blocks.css`.

use hypertext::Raw;
use hypertext::prelude::*;

/// A word as HTML writes it, so that it can be put between tags and into quotes.
fn escaped(word: &str) -> String {
    let mut html = String::with_capacity(word.len());
    for c in word.chars() {
        match c {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            c => html.push(c),
        }
    }
    html
}

/// Button component.
///
/// # Arguments
///
/// * `text` - Button label
/// * `variant` - "filled" for what the page is for, "outlined" for everything else
/// * `size` - Optional: "small"
/// * `extra_attrs` - Attributes as they are written in HTML; not escaped, so nothing a person has typed (e.g., `r#"data-on:click="@post('/api/save')""#`)
///
/// # Example
///
/// ```no_run
/// use ironstar::presentation::components::button;
/// let btn = button("Save", "filled", None, r#"data-on:click="@post('/api/save')""#);
/// ```
pub fn button(text: &str, variant: &str, size: Option<&str>, extra_attrs: &str) -> impl Renderable {
    let class = match size {
        Some(s) => format!("button {} {}", variant, s),
        None => format!("button {}", variant),
    };

    let (class, text) = (escaped(&class), escaped(text));
    // XSS SAFETY: everything but `extra_attrs` is escaped
    let html = if extra_attrs.is_empty() {
        format!(r#"<button class="{class}">{text}</button>"#)
    } else {
        format!(r#"<button class="{class}" {extra_attrs}>{text}</button>"#)
    };

    Raw::dangerously_create(html)
}

/// Text field with its label above it.
///
/// # Arguments
///
/// * `name` - Input name attribute
/// * `label` - What to write into it
/// * `extra_attrs` - Attributes of the input as they are written in HTML; not escaped, so nothing a person has typed
///
/// # Example
///
/// ```no_run
/// use ironstar::presentation::components::text_field;
/// let field = text_field("email", "Email", r#"data-model="email""#);
/// ```
pub fn text_field(name: &str, label: &str, extra_attrs: &str) -> impl Renderable {
    let (name, label) = (escaped(name), escaped(label));
    // XSS SAFETY: everything but `extra_attrs` is escaped
    let space = if extra_attrs.is_empty() { "" } else { " " };
    let html = format!(
        r#"<label class="field">{label}<input type="text" name="{name}"{space}{extra_attrs}></label>"#
    );

    Raw::dangerously_create(html)
}

/// Checkbox component.
///
/// # Arguments
///
/// * `name` - Input name attribute
/// * `checked` - Whether the checkbox is checked
/// * `extra_attrs` - Attributes as they are written in HTML; not escaped, so nothing a person has typed
///
/// # Example
///
/// ```no_run
/// use ironstar::presentation::components::checkbox;
/// let cb = checkbox("agree", false, r#"data-model="agreed""#);
/// ```
pub fn checkbox(name: &str, checked: bool, extra_attrs: &str) -> impl Renderable {
    let checked_attr = if checked { " checked" } else { "" };

    let name = escaped(name);
    // XSS SAFETY: everything but `extra_attrs` is escaped
    let html = if extra_attrs.is_empty() {
        format!(r#"<input type="checkbox" name="{name}"{checked_attr}>"#)
    } else {
        format!(r#"<input type="checkbox" name="{name}"{checked_attr} {extra_attrs}>"#)
    };

    Raw::dangerously_create(html)
}

/// Loading spinner component with signal-based visibility.
///
/// The spinner is shown/hidden via Datastar's `data-show` directive.
///
/// # Arguments
///
/// * `signal_name` - Name of the Datastar signal controlling visibility
///
/// # Example
///
/// ```no_run
/// use ironstar::presentation::components::loading_spinner;
/// let spinner = loading_spinner("isLoading");
/// // Renders: <span class="loading-spinner" data-show="$isLoading" ...>
/// ```
pub fn loading_spinner(signal_name: &str) -> impl Renderable {
    let data_show = format!("${}", escaped(signal_name));
    let svg = r#"<svg class="spinner" viewBox="0 0 24 24" width="20" height="20"><circle cx="12" cy="12" r="10" stroke="currentColor" stroke-width="3" fill="none" opacity="0.3"/><path d="M12 2a10 10 0 0 1 10 10" stroke="currentColor" stroke-width="3" fill="none" stroke-linecap="round"/></svg>"#;

    // XSS SAFETY: the name is escaped, the svg is static
    let html = format!(
        r#"<span class="loading-spinner" data-show="{data_show}" aria-label="Loading">{svg}</span>"#
    );

    Raw::dangerously_create(html)
}

/// A place for an icon, by its name.
///
/// Writes a `span` with the name of the icon, in `data-icon` and as its text. Nothing here
/// draws the icon.
///
/// # Arguments
///
/// * `name` - Icon name (e.g., "check", "trash-2", "plus")
/// * `size` - Optional: "small" or "large"
///
/// # Example
///
/// ```no_run
/// use ironstar::presentation::components::icon;
/// let icon_elem = icon("check", Some("small"));
/// ```
pub fn icon(name: &str, size: Option<&str>) -> impl Renderable {
    let class = match size {
        Some(s) => format!("icon {}", s),
        None => "icon".to_string(),
    };

    maud! {
        span class=(class) "data-icon"=(name) { (name) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_escaped() {
        let bad = r#""><script>alert(1)</script>"#;
        for html in [
            button(bad, bad, Some(bad), "").render().into_inner(),
            text_field(bad, bad, "").render().into_inner(),
            checkbox(bad, false, "").render().into_inner(),
            loading_spinner(bad).render().into_inner(),
        ] {
            assert!(
                !html.contains("<script") && !html.contains("\"\""),
                "{html}"
            );
        }
    }

    #[test]
    fn button_renders_with_variant() {
        let btn = button("Save", "filled", None, "").render();
        let html = btn.as_inner();

        assert!(html.contains(r#"class="button filled""#));
        assert!(html.contains(">Save</button>"));
    }

    #[test]
    fn button_renders_with_size() {
        let btn = button("Submit", "outlined", Some("small"), "").render();
        let html = btn.as_inner();

        assert!(html.contains(r#"class="button outlined small""#));
    }

    #[test]
    fn button_renders_with_extra_attrs() {
        let btn = button(
            "Click",
            "outlined",
            None,
            r#"data-on:click="@post('/api')""#,
        )
        .render();
        let html = btn.as_inner();

        assert!(html.contains(r#"data-on:click="@post('/api')""#));
    }

    #[test]
    fn text_field_renders_structure() {
        let field = text_field("username", "Username", "").render();
        let html = field.as_inner();

        assert!(html.contains(r#"name="username""#));
        assert!(html.contains(r#"<label class="field">Username<input"#));
    }

    #[test]
    fn text_field_renders_with_extra_attrs() {
        let field = text_field("email", "Email", r#"data-model="email""#).render();
        let html = field.as_inner();

        assert!(html.contains(r#"data-model="email""#));
    }

    #[test]
    fn checkbox_renders_unchecked() {
        let cb = checkbox("agree", false, "").render();
        let html = cb.as_inner();

        assert!(html.contains(r#"type="checkbox""#));
        assert!(html.contains(r#"name="agree""#));
        assert!(!html.contains("checked"));
    }

    #[test]
    fn checkbox_renders_checked() {
        let cb = checkbox("terms", true, "").render();
        let html = cb.as_inner();

        assert!(html.contains("checked"));
    }

    #[test]
    fn checkbox_renders_with_extra_attrs() {
        let cb = checkbox("opt", false, r#"data-model="optIn""#).render();
        let html = cb.as_inner();

        assert!(html.contains(r#"data-model="optIn""#));
    }

    #[test]
    fn loading_spinner_renders_with_signal() {
        let spinner = loading_spinner("isLoading").render();
        let html = spinner.as_inner();

        assert!(html.contains(r#"class="loading-spinner""#));
        assert!(html.contains(r#"data-show="$isLoading""#));
        assert!(html.contains(r#"aria-label="Loading""#));
        assert!(html.contains("<svg"));
    }

    #[test]
    fn icon_renders_with_name() {
        let ic = icon("check", None).render();
        let html = ic.as_inner();

        assert!(html.contains(r#"class="icon""#));
        assert!(html.contains(r#"data-icon="check""#));
    }

    #[test]
    fn icon_renders_with_size() {
        let ic = icon("trash-2", Some("small")).render();
        let html = ic.as_inner();

        assert!(html.contains(r#"class="icon small""#));
    }
}
