# Tutorial: to-do list

This guide follows ironstar's smallest aggregate, the to-do list, from its rules to its live page, and then adds an input field to the page for an existing command and shows the result in two browser windows.
A new command starts in the specification: [Adding commands and rules](adding-commands-and-rules.md).
The guide assumes the development shell and the running server of [Getting started](getting-started.md), and some knowledge of Rust and HTTP.

Open <http://127.0.0.1:3000/todos> in two windows.
Add an entry in one window: the other shows it without a reload.
Mark it as complete, delete it, stop the server with Ctrl-C and start it again: both windows reconnect automatically and show the same list as before.

## Code walkthrough: the to-do list

Each entry of the list is one aggregate, and the whole feature has five parts.

| Part | Where |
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
`decide` matches on the command and the state and returns events or a rejection:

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

Two details matter for a command of your own.
`TodoText::new` is a smart constructor: it trims the text and rejects an empty text or one of more than 500 characters, so an event contains only valid text.
Completing an entry that is already complete returns no events and no error, so the command is idempotent.

`evolve` folds one event into the state, with an arm for every variant and no catch-all, so code with a new event does not compile until the event is handled.
The state is never stored: it is the fold of `evolve` over the events of the stream, recomputed for each command.

`view.rs` contains the read model: `todo_view()` folds the events of all entries into `TodoViewState`, the list with its counts, which the page shows.

### The tests

The unit tests in `decider.rs` have the given-when-then structure: the events so far, a command, the expected events.

```rust
DeciderTestSpecification::default()
    .for_decider(todo_decider())
    .given(vec![])
    .when(TodoCommand::Create { id, text: "Buy groceries".to_string(), created_at: ts })
    .then(vec![TodoEvent::Created { id, text: sample_text(), created_at: ts }]);
```

`tests/todo_cases.rs` checks the rules against the specification.
`spec/Ironstar/Todo.lean` defines the same aggregate in Lean 4.
From this definition 3,602 test vectors are generated: sequences of up to four commands with the expected events or rejection at each step, and sequences of events with the expected state.
The test `answers_as_the_lean` replays them through `decide`, `evolve` and the view and requires the same results.

### The route and the handler

`list()` in `presentation/todo.rs` is the route table of the feature, mounted at `/todos`.
Each command has a name, an HTTP method, a path, the permission it requires, and a handler:

```rust
List::default()
    .page("/", todo_page_handler)
    .read("/api/feed", READ, todo_feed_handler)
    .command("todo create", Post, "/api", CHANGE, create_todo)
    .command("todo complete", Post, "/api/{id}/complete", CHANGE, complete_todo)
    // and so on for the other routes
```

A handler converts the request into a command, adds the nondeterministic inputs, a new ID and the time, which the rules must not generate themselves, and executes the command against the event log:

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
`Mine` restricts the repository to the streams of the requesting user, and `Once` extracts the request's idempotency key, so that a command that arrives twice with the same key is stored once.

The handler responds with `202 Accepted` and not with the new list.
The page that sent the command receives the result through its live feed, as every other open page does.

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

`GET /todos/api/feed` is a stream of server-sent events.
On each notification for `Todo`, `list_since` reads the log again, folds the view, and sends the list and the footer as HTML fragments.
[Datastar](https://data-star.dev) in the browser replaces the elements that have the same `id`, here `todo-list` and `todo-footer`.
The browser holds no application state: a control only sends a command, such as the checkbox with `data-on:change="@post('/todos/api/{id}/complete')"`.

### What is stored

Only events are stored for the list.
While the server is stopped, any SQLite client can read them; never open the file while ironstar runs.
The development shell does not include `sqlite3`; `nix shell nixpkgs#sqlite` provides it.

```sh
sqlite3 data/ironstar.db "select id, aggregate_type, event_type, payload from events where aggregate_type = 'Todo'"
```

```
13|Todo|Created|{"type":"Created","id":"1bb03618-52d2-4d1b-8e87-35141b3d686e","text":"Calibrate the thermometer","created_at":"2026-12-28T18:03:59.667580Z"}
```

The first number is the event's position in the whole log; with `--local`, positions 1 to 12 belong to the bundled datasets, four events for each.
The payload is the serde serialization of `TodoEvent`, so that enum defines the storage format: a field added later must be optional, because old events do not contain it.
Nothing is ever removed from the event log: deleting an entry appends a `Deleted` event, after which the view omits the entry.

## Exercise: rename an entry

The rules already allow changing the text of an entry: `TodoCommand::UpdateText` is implemented in `decide`, `evolve` and the view, specified in Lean and covered by the 3,602 test vectors.
ironstar has no route that issues the command, so a text cannot be changed in the browser.
You add the route, the handler and the field on the page; the rules and the specification stay as they are.

Start the development server with automatic rebuilds instead of `just rust serve`:

```sh
just develop
```

This is `nix run .#dev-platform -- up -t=false`: it runs the server under `cargo watch` and rebuilds the files under `web/` when they change, on the same address and the same database file.
After each saved Rust file the server is rebuilt and restarted, which takes about 20 seconds, and the open pages reload automatically.
Stop it with Ctrl-C.

**1. The handler**, in `crates/ironstar/src/presentation/todo.rs`, next to `uncomplete_todo`:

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

**3. The expected command list.**
Every command in ironstar's route tables is listed in `crates/ironstar/tests/all/commands.txt` with the permission it requires, and a test compares that file with the route tables.

```sh
cargo nextest run -p ironstar every_command
```

The test fails and prints the command list generated from the route tables, including the new line.
Add that line to `commands.txt` after `todo uncomplete`, and the test passes:

```
todo rename: change, Post /todos/api/{id}/text
```

**4. The field on the page**, in `todo_item` of `crates/ironstar/src/presentation/todo_templates.rs`.
Insert this above the `maud!` block, after `delete_attrs`:

```rust
    // Sent when the field is left or Enter is pressed. A refused text gives way to the one shown.
    let rename = format!("@post('/todos/api/{id}/text', {{payload: {{text: el.value}}}})");
    let refused = "evt.detail.el === el && ['error', 'retries-failed'].includes(evt.detail.type) && (el.value = el.defaultValue)";
```

In the block, the text of an active entry becomes an input field; replace `span { (text) }` in the `@else` branch:

```rust
                    input
                        type="text"
                        aria-label="Text of the entry"
                        value=(text)
                        "data-on:change"=(rename)
                        "data-on:datastar-fetch"=(refused)
                        "data-indicator"=(indicator_signal);
```

**5. Test the change.**
When the server is running again, reload <http://127.0.0.1:3000/todos> in both windows.
Change the text of an entry in one window and press Enter: the other window shows the new text.
Clear the field and press Enter: the server responds with status 400, the page says "The server refused this, and nothing was changed.", and the field is reset to the stored text, because `TodoText::new` rejected the empty text inside `decide`.
The event log now contains a `TextUpdated` event after the `Created` event.

Before a commit, run `just rust check` for formatting, lints and all tests.

### Changing the specification

This change needed no Lean because it only added a route and an input field for an existing command.
A new command, a new event, a new field of either, or a changed rule starts in `spec/Ironstar/Todo.lean`: the test vectors are regenerated from the specification, and the Rust code is changed until `answers_as_the_lean` passes.
[Adding commands and rules](adding-commands-and-rules.md) has the steps for each kind of change and says which check fails when a step is omitted.

## Next steps

- [How a command is processed](../../crates/README.md#how-a-command-is-processed): the path of a request like the one you just added, step by step through the crates.
- [Adding commands and rules](adding-commands-and-rules.md): a new field, a new command, a new aggregate with a page.
- [Depending on individual crates](your-own-application.md#depending-on-individual-crates): event store, sign-in, workflows and live pages in another axum program.
