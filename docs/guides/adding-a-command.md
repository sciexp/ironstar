# Adding a button for a command

This guide follows ironstar's smallest aggregate, the to-do list, from its rules to its live page, and then gives an existing command a field on the page, which you see working in two browser windows.
A command that does not exist yet begins in the specification: [Adding a command and its event](changing-the-rules.md).
It assumes the development shell and the running server of [Getting started](getting-started.md), and some Rust and HTTP.

Open <http://127.0.0.1:3000/todos> in two windows.
Add an entry in one: the other shows it without a reload.
Tick it, delete it, stop the server with Ctrl-C and start it again: both windows reconnect by themselves and show the list as it was.

## Code walkthrough: the to-do list

One entry of the list is one aggregate, and the whole feature is five pieces.

| Piece | Where |
|---|---|
| Rules: commands, events, `decide`, `evolve`, the read model | `crates/ironstar-todo/src/` |
| Tests of the rules | `crates/ironstar-todo/src/decider.rs`, `crates/ironstar-todo/tests/todo_cases.rs` |
| Routes and handlers | `crates/ironstar/src/presentation/todo.rs` |
| HTML | `crates/ironstar/src/presentation/todo_templates.rs` |
| Queries | `crates/ironstar/src/application/todo/queries.rs` |

### The decider

`ironstar-todo` does no I/O and reads no clock.
A command carries raw input and the time; an event carries validated values.

```rust
pub enum TodoCommand {
    Create { id: TodoId, text: String, created_at: DateTime<Utc> },
    UpdateText { id: TodoId, text: String, updated_at: DateTime<Utc> },
    Complete { id: TodoId, completed_at: DateTime<Utc> },
    Uncomplete { id: TodoId, uncompleted_at: DateTime<Utc> },
    Delete { id: TodoId, deleted_at: DateTime<Utc> },
    Clear { id: TodoId, cleared_at: DateTime<Utc> },
}

pub enum TodoEvent {
    Created { id: TodoId, text: TodoText, created_at: DateTime<Utc> },
    TextUpdated { id: TodoId, text: TodoText, updated_at: DateTime<Utc> },
    Completed { id: TodoId, completed_at: DateTime<Utc> },
    Uncompleted { id: TodoId, uncompleted_at: DateTime<Utc> },
    Deleted { id: TodoId, deleted_at: DateTime<Utc> },
}
```

`todo_decider()` in `decider.rs` returns a `Decider`, a struct of `ironstar-core`: `decide`, `evolve` and the initial state `None`, the stream without events.
`decide` matches on the command and the state and returns events or a refusal:

```rust
fn decide(command: &TodoCommand, state: &Option<TodoState>) -> Result<Vec<TodoEvent>, TodoError> {
    match (command, state) {
        (TodoCommand::Create { id, text, created_at }, None) => {
            let validated_text = TodoText::new(text.clone())?;
            Ok(vec![TodoEvent::Created { id: *id, text: validated_text, created_at: *created_at }])
        }
        (TodoCommand::Create { .. }, Some(_)) => Err(TodoError::already_exists()),

        (TodoCommand::Complete { id, completed_at }, Some(s)) if s.is_active() => {
            Ok(vec![TodoEvent::Completed { id: *id, completed_at: *completed_at }])
        }
        (TodoCommand::Complete { .. }, Some(s)) if s.is_completed() => Ok(vec![]),
        (TodoCommand::Complete { .. }, _) => Err(TodoError::cannot_complete()),
        // and so on for the other commands
    }
}
```

Two things in it matter for a command of your own.
`TodoText::new` is a smart constructor: it trims the text and refuses an empty one or one of more than 500 characters, so an event holds only a valid text.
Completing an entry that is already complete returns no events and no error, so a repeated request is harmless.

`evolve` folds one event into the state, with an arm for every variant and no catch-all, so a new event does not compile until it is handled.
The state is never stored: it is the fold of `evolve` over the events of the stream, computed anew for each command.

`view.rs` has the read model: `todo_view()` folds the events of all entries into `TodoViewState`, the list with its counts, which is what the page shows.

### The tests

The unit tests in `decider.rs` are given-when-then: events so far, a command, the events expected.

```rust
DeciderTestSpecification::default()
    .for_decider(todo_decider())
    .given(vec![])
    .when(TodoCommand::Create { id, text: "Buy groceries".to_string(), created_at: ts })
    .then(vec![TodoEvent::Created { id, text: sample_text(), created_at: ts }]);
```

`tests/todo_cases.rs` holds the rules to the specification.
`spec/Ironstar/Todo.lean` defines the same aggregate in Lean 4 and prints 3,602 cases, sequences of up to four commands with the expected events or refusal at each step, and sequences of events with the expected state; the test `answers_as_the_lean` replays them through `decide`, `evolve` and the view and requires the same answers.

### The route and the handler

`list()` in `presentation/todo.rs` is the route table of the feature, mounted below `/todos`.
Each command has a name, a verb, a path, the right it needs, and a handler:

```rust
List::default()
    .page("/", todo_page_handler)
    .read("/api/feed", READ, todo_feed_handler)
    .command("todo create", Post, "/api", CHANGE, create_todo)
    .command("todo complete", Post, "/api/{id}/complete", CHANGE, complete_todo)
    // and so on for the other routes
```

A handler turns the request into a command, adds what the rules must not produce themselves, a new id and the time, and gives the command to the log:

```rust
pub async fn create_todo(
    Mine(state): Mine<TodoAppState>,
    Once(sent, Json(request)): Once<Json<CreateTodoRequest>>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let id = TodoId::new();
    let command = TodoCommand::Create { id, text: request.text, created_at: Utc::now() };
    let given = given(&state.repo, state.event_bus.as_deref(), command, sent.as_ref()).await?;
    // answers 202 Accepted with the id and the number of events
}
```

`given` is the whole write path.
In one write transaction it reads the events of the stream, folds them with `evolve`, calls `decide`, and appends the new events; then it publishes a notification that the aggregate type `Todo` has changed.
`Mine` restricts the repository to the streams of the person who asks, and `Once` takes the request's idempotency key, under which a command that arrives twice is stored once.

The handler answers `202 Accepted` and not the new list.
The page that sent the command learns the result as every other open page does.

### The page and its live feed

`todo_page_handler` runs `query_all_todos`, which folds `todo_view` over all `Todo` events, and renders `todo_page` from `todo_templates.rs`.
The templates are Rust functions that return HTML, checked at compile time.
The container of the list opens the feed as soon as the page has loaded:

```rust
div id="todo-app" class="stack" "data-init"=(keep("/todos/api/feed")) {
    (add_todo_form())
    (todo_list(todos))
    (todo_footer(active, completed))
}
```

`GET /todos/api/feed` is a server-sent event stream.
On each notification for `Todo`, `list_since` reads the log again, folds the view, and sends the list and the footer as HTML fragments.
[Datastar](https://data-star.dev) in the browser replaces the elements that have the same `id`, here `todo-list` and `todo-footer`.
The browser holds no application state: a control only sends a command, such as the checkbox with `data-on:change="@post('/todos/api/{id}/complete')"`.

### What is stored

Events, and nothing else about the list.
With the server stopped, any SQLite client reads them; never open the file while ironstar runs.
The development shell has no `sqlite3`; `nix shell nixpkgs#sqlite` brings one.

```sh
sqlite3 data/ironstar.db "select id, aggregate_type, event_type, payload from events where aggregate_type = 'Todo'"
```

```
13|Todo|Created|{"type":"Created","id":"1bb03618-52d2-4d1b-8e87-35141b3d686e","text":"Calibrate the thermometer","created_at":"2026-12-28T18:03:59.667580Z"}
```

The first number is the event's place in the whole log; with `--local`, places 1 to 12 went to the bundled datasets, four events for each.
The payload is the serde form of `TodoEvent`, so that enum is the stored format: a field added later has to be optional, because old events lack it.
Nothing is ever removed from the log, and a deleted entry is a `Deleted` event after which the view leaves the entry out.

## Exercise: rename an entry

The rules already allow changing the text of an entry: `TodoCommand::UpdateText` is decided, folded, shown by the view, specified in Lean and covered by the 3,602 cases.
The program has no route that gives the command, so a text cannot be changed in the browser.
You add the route, the handler and the field on the page; the rules and the specification stay as they are.

Start the edit loop in place of `just rust serve`:

```sh
just develop
```

This is `nix run .#dev-platform -- up -t=false`: it runs the server under `cargo watch` and rebuilds the files under `web/` when they change, on the same address and the same database file.
After each saved Rust file the server is rebuilt and restarted, which takes some 20 seconds, and the open pages reconnect.
Stop it with Ctrl-C.

**1. The handler**, in `crates/ironstar/src/presentation/todo.rs`, beside `uncomplete_todo`:

```rust
/// Request body for a new text of a todo.
#[derive(Debug, Deserialize)]
pub struct RenameTodoRequest {
    /// The new text.
    pub text: String,
}

/// POST /todos/api/{id}/text - Give a todo another text.
///
/// - `202 Accepted` with the event count
/// - `400 Bad Request` if the text is empty or too long
/// - `404 Not Found` if the todo does not exist or was deleted
#[instrument(name = "handler.todo.rename", skip_all)]
pub async fn rename_todo(
    Mine(state): Mine<TodoAppState>,
    Path(id): Path<Uuid>,
    Once(sent, Json(request)): Once<Json<RenameTodoRequest>>,
) -> Result<(StatusCode, Json<CommandResponse>), AppError> {
    let command = TodoCommand::UpdateText {
        id: TodoId::from_uuid(id),
        text: request.text,
        updated_at: Utc::now(),
    };
    let bus = state.event_bus.as_deref();
    let events = given(&state.repo, bus, command, sent.as_ref())
        .await?
        .events;

    Ok((
        StatusCode::ACCEPTED,
        Json(CommandResponse {
            id,
            events_count: events.len(),
        }),
    ))
}
```

**2. The route**, in `list()` of the same file, after `"todo uncomplete"`:

```rust
        .command("todo rename", Post, "/api/{id}/text", CHANGE, rename_todo)
```

**3. The test that has to change.**
Every command in the program's route tables stands in `crates/ironstar/tests/all/commands.txt` with the right it needs, and a test compares that file with the route tables.

```sh
cargo nextest run -p ironstar every_command
```

It fails and prints the list as the routes have it, with the new line.
Add that line to `commands.txt` after `todo uncomplete`, and the test passes:

```
todo rename: change, Post /todos/api/{id}/text
```

**4. The field on the page**, in `todo_item` of `crates/ironstar/src/presentation/todo_templates.rs`.
Above the `maud!` block, after `delete_attrs`:

```rust
    // Sent when the field is left or Enter is pressed. A refused text gives way to the one shown.
    let rename = format!("@post('/todos/api/{id}/text', {{payload: {{text: el.value}}}})");
    let refused = "evt.detail.el === el && ['error', 'retries-failed'].includes(evt.detail.type) && (el.value = el.defaultValue)";
```

In the block, the text of an open entry becomes a field; replace `span { (text) }` in the `@else` branch:

```rust
                    input
                        type="text"
                        aria-label="Text of the entry"
                        value=(text)
                        "data-on:change"=(rename)
                        "data-on:datastar-fetch"=(refused)
                        "data-indicator"=(indicator_signal);
```

**5. See it.**
When the server is up again, reload <http://127.0.0.1:3000/todos> in both windows.
Change the text of an entry in one window and press Enter: the other window shows the new text.
Empty the field and press Enter: the server answers 400, the page says "The server refused this, and nothing was changed.", and the field takes the stored text back, because `TodoText::new` refused the empty text inside `decide`.
The log now holds a `TextUpdated` event after the `Created` one.

`just rust check` runs formatting, lints and all tests before a commit.

### Changing the specification

This change needed no Lean because it added a way to give a command that the rules already had.
A new command, a new event, a new field of either, or a changed rule begins in `spec/Ironstar/Todo.lean`: the case file is printed again from the specification, and the Rust is changed until `answers_as_the_lean` passes.
[Adding a command and its event](changing-the-rules.md) has the steps for each kind of change and says what stops you when one is forgotten.

## Next steps

- [How a command is processed](../../crates/README.md#how-a-command-is-processed): the request you just added, step by step through the crates.
- [Adding a command and its event](changing-the-rules.md): a new field, a new command, a new aggregate with a page.
- [Building on single crates](your-own-application.md#building-on-single-crates): event store, sign-in, workflows and live pages in another axum program.
