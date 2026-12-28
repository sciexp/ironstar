//! Todo hypertext templates for Datastar-driven UI.
//!
//! These templates render HTML fragments for the Todo example application,
//! demonstrating Datastar integration with hypertext's lazy rendering.

use hypertext::prelude::*;

use crate::infrastructure::assets::AssetManifest;
use crate::presentation::components::{button, checkbox, loading_spinner, text_field};
use crate::presentation::layout::{base_layout, keep};
use crate::presentation::once::Keyed;
use ironstar_todo::TodoItemView;

/// Complete todo page with base layout.
pub fn todo_page(manifest: &AssetManifest, todos: &[TodoItemView]) -> impl Renderable {
    let content = maud! {
        main class="center stack" {
            h1 { "To-do list" }
            p class="text-2" { "A Datastar + Rust demonstration" }

            (todo_app(todos))
        }
    };

    base_layout(manifest, "To-do list", content)
}

/// Todo application container with SSE connection.
pub fn todo_app(todos: &[TodoItemView]) -> impl Renderable {
    let total = todos.len();
    let completed = todos.iter().filter(|t| t.completed).count();
    let active = total - completed;

    maud! {
        div
            id="todo-app"
            class="stack"
            "data-init"=(keep("/todos/api/feed"))
        {
            (add_todo_form())

            (todo_list(todos))

            (todo_footer(active, completed))
        }
    }
}

/// Form for adding new todos.
///
/// By default Datastar cancels the request a form still has running when the form sends the
/// next one, and the entry sent first would be lost.
///
/// The field is emptied when the server has taken the entry: what it refuses stays there to be
/// mended, and so does what somebody has typed in the meantime. The same text is not sent again
/// while it is under way.
///
/// The entry goes out under an idempotency key, see [`Keyed`]: sent again, it is added once.
fn add_todo_form() -> impl Renderable {
    let once = Keyed::new("_added");
    let signals = format!("{{{}}}", once.signal());
    let submit = format!(
        "($_added_under > 0 && $input === $_added_last) || ({}, @post('/todos/api', {{payload: {{text: $input}}, {}, requestCancellation: 'disabled'}}))",
        once.next("$input"),
        once.header()
    );
    // The answer to one text does not empty a field that holds another, sent or typed since.
    let heard = once.heard("$input === $_added_last && ($input = '')");
    maud! {
        form
            class="cluster"
            "data-signals"=(signals)
            "data-on:submit__prevent"=(submit)
            "data-on:datastar-fetch"=(heard)
            "data-indicator"="isFetching"
        {
            (text_field(
                "input",
                "What needs to be done?",
                r#"data-bind:input"#
            ))
            (button(
                "Add",
                "filled",
                None,
                r#"type="submit""#
            ))
            (loading_spinner("isFetching"))
        }
    }
}

/// List of todo items.
pub fn todo_list(todos: &[TodoItemView]) -> impl Renderable {
    maud! {
        ul id="todo-list" class="stack" {
            @for todo in todos {
                (todo_item(todo))
            }
            @if todos.is_empty() {
                li { "Nothing to do yet." }
            }
        }
    }
}

/// Single todo item row.
pub fn todo_item(todo: &TodoItemView) -> impl Renderable {
    let id = todo.id.to_string();
    let indicator_signal = format!("fetching_{}", todo.id);

    // What a change of the box means depends on what it showed.
    let change = if todo.completed {
        "uncomplete"
    } else {
        "complete"
    };
    // The browser ticks the box before the server has answered. After a failure nothing arrives
    // that would put it back.
    let shown = todo.completed;
    let checkbox_attrs = format!(
        r#"data-on:change="@post('/todos/api/{id}/{change}')" data-on:datastar-fetch="evt.detail.el === el && ['error', 'retries-failed'].includes(evt.detail.type) && (el.checked = {shown})" data-indicator="{indicator_signal}""#
    );

    let delete_attrs = format!(
        r#"data-on:click="@delete('/todos/api/{}')" data-indicator="{}""#,
        id, indicator_signal
    );

    // maud's () interpolation automatically escapes content for XSS safety,
    // so we pass the raw text and let maud handle escaping
    let text = &todo.text;
    let completed = todo.completed;

    maud! {
        li
            id=(format!("todo-{}", id))
            class="cluster"
            "data-id"=(id)
        {
            label class="cluster" {
                (checkbox("completed", completed, &checkbox_attrs))
                @if completed {
                    span class="completed text-strikethrough" { (text) }
                } @else {
                    span { (text) }
                }
            }

            (button(
                "Delete",
                "outlined",
                Some("small"),
                &delete_attrs
            ))

            (loading_spinner(&indicator_signal))
        }
    }
}

/// Footer with item count and filter buttons.
///
/// The `<footer>` element is always rendered so that Datastar's
/// PatchElements can morph it via the `#todo-footer` id,
/// even when the page initially loads with zero todos. When there
/// are no todos (active + completed == 0), the footer is rendered
/// as an empty element with `display: none`.
pub fn todo_footer(active: usize, completed: usize) -> impl Renderable {
    let total = active + completed;
    let item_word = if active == 1 { "item" } else { "items" };

    maud! {
        @if total > 0 {
            footer id="todo-footer" class="cluster" {
                span class="text-2" {
                    strong { (active) }
                    " " (item_word) " left"
                }

                @if completed > 0 {
                    (button(
                        "Clear completed",
                        "outlined",
                        Some("small"),
                        r#"data-on:click="@delete('/todos/api/completed')" data-indicator="clearing""#
                    ))
                    (loading_spinner("clearing"))
                }
            }
        } @else {
            footer id="todo-footer" class="cluster" style="display:none" {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn sample_todo(text: &str, completed: bool) -> TodoItemView {
        TodoItemView {
            id: Uuid::new_v4(),
            text: text.to_string(),
            completed,
        }
    }

    #[test]
    fn todo_list_renders_empty() {
        let todos: Vec<TodoItemView> = vec![];
        let html = todo_list(&todos).render();
        let body = html.as_inner();

        assert!(body.contains(r#"<ul id="todo-list""#));
        assert!(body.contains("</ul>"));
    }

    #[test]
    fn todo_list_renders_items() {
        let todos = vec![
            sample_todo("Buy groceries", false),
            sample_todo("Walk the dog", true),
        ];
        let html = todo_list(&todos).render();
        let body = html.as_inner();

        assert!(body.contains("Buy groceries"));
        assert!(body.contains("Walk the dog"));
        assert!(body.contains("<li"));
    }

    #[test]
    fn todo_item_escapes_xss() {
        let todo = sample_todo("<script>alert(1)</script>", false);
        let html = todo_item(&todo).render();
        let body = html.as_inner();

        // maud auto-escapes text content, preventing XSS
        assert!(!body.contains("<script>"));
        assert!(body.contains("&lt;script&gt;"));
    }

    #[test]
    fn add_todo_form_has_datastar_attrs() {
        let html = add_todo_form().render();
        let body = html.as_inner();

        assert!(body.contains("data-on:submit"));
        assert!(body.contains("data-bind:input"));
        assert!(body.contains(r#"data-indicator="isFetching""#));
    }

    #[test]
    fn todo_footer_shows_count() {
        let html = todo_footer(3, 2).render();
        let body = html.as_inner();

        assert!(body.contains("3"));
        assert!(body.contains("items"));
        assert!(body.contains("Clear completed"));
    }

    #[test]
    fn todo_footer_singular_item() {
        let html = todo_footer(1, 0).render();
        let body = html.as_inner();

        assert!(body.contains("1"));
        assert!(body.contains("item left"));
        assert!(!body.contains("Clear completed"));
    }

    #[test]
    fn todo_footer_empty_renders_hidden() {
        let html = todo_footer(0, 0).render();
        let body = html.as_inner();

        assert!(body.contains("<footer"));
        assert!(body.contains("display:none"));
        assert!(!body.contains("items left"));
        assert!(!body.contains("item left"));
    }
}
