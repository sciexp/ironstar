# Workspace dependency DAG

The ironstar Cargo workspace contains 15 crates organized into four role-based layers.
Edges in the diagram represent workspace-internal path dependencies only.
Each crate has its own README with module structure, type documentation, and cross-links to the corresponding [specification](../spec/README.md).

```mermaid
flowchart TD
    subgraph Foundation["Foundation"]
        core["ironstar-core\n(domain traits, error types)"]
        shared["ironstar-shared-kernel\n(cross-domain value objects)"]
        run["ironstar-run\n(what must be known about data)"]
    end

    subgraph Domain["Domain"]
        todo["ironstar-todo\n(Todo aggregate)"]
        session["ironstar-session\n(Session aggregate)"]
        analytics["ironstar-analytics\n(Catalog, QuerySession)"]
        workspace["ironstar-workspace\n(5 aggregates)"]
        pelts["ironstar-predator-prey\n(the counted pelts)"]
    end

    subgraph Infrastructure["Infrastructure"]
        database["ironstar-database\n(the one file,\nkept by Turso)"]
        evstore["ironstar-event-store\n(EventRepository)"]
        evbus["ironstar-event-bus\n(ZenohEventBus)"]
        ainfra["ironstar-analytics-infra\n(tables in Lance,\nqueries by DataFusion)"]
        workflow["ironstar-workflow\n(steps that survive,\nby duroxide)"]
        sstore["ironstar-session-store\n(which browser\nhas which session)"]
    end

    subgraph Binary["Binary (composition root)"]
        app["ironstar\n(axum routes, handlers, SSE)"]
    end

    %% Domain crate dependencies
    todo --> core
    session --> core
    session --> shared
    analytics --> core
    workspace --> core
    workspace --> shared
    workspace --> analytics
    pelts --> run

    %% Infrastructure crate dependencies
    evstore --> core
    evstore --> database
    evbus --> core
    ainfra --> core
    sstore --> core
    sstore --> database
    workflow --> database

    %% Binary crate dependencies
    app --> core
    app --> todo
    app --> session
    app --> analytics
    app --> workspace
    app --> pelts
    app --> run
    app --> database
    app --> evstore
    app --> evbus
    app --> ainfra
    app --> sstore
    app --> workflow

    %% Layer styling
    style Foundation fill:#e8f4f8,stroke:#2980b9
    style Domain fill:#fef9e7,stroke:#f39c12
    style Infrastructure fill:#f5eef8,stroke:#8e44ad
    style Binary fill:#eafaf1,stroke:#27ae60
```

## Crate documentation

| Crate | README | Spec counterpart |
|-------|--------|-----------------|
| ironstar-core | [README](ironstar-core/README.md) | [spec/](../spec/Ironstar/Decider.lean) |
| ironstar-shared-kernel | [README](ironstar-shared-kernel/README.md) | [spec/](../spec/Ironstar/Session.lean) |
| ironstar-todo | [README](ironstar-todo/README.md) | [spec/](../spec/Ironstar/Todo.lean) |
| ironstar-session | [README](ironstar-session/README.md) | [spec/](../spec/Ironstar/Session.lean) |
| ironstar-analytics | [README](ironstar-analytics/README.md) | [spec/](../spec/Ironstar/Analytics.lean) |
| ironstar-workspace | [README](ironstar-workspace/README.md) | [spec/](../spec/Ironstar/Workspace.lean) |
| ironstar-database | [README](ironstar-database/README.md) | none: the specification says what is kept, not by what |
| ironstar-workflow | [README](ironstar-workflow/README.md) | [spec/](../spec/Ironstar/Workflow.lean) |
| ironstar-event-store | [README](ironstar-event-store/README.md) | [spec/](../spec/Ironstar/Log.lean) |
| ironstar-event-bus | [README](ironstar-event-bus/README.md) | [spec/](../spec/Ironstar/Feed.lean) |
| ironstar-analytics-infra | [README](ironstar-analytics-infra/README.md) | (no spec counterpart) |
| ironstar-session-store | [README](ironstar-session-store/README.md) | (no spec counterpart) |
| ironstar | [README](ironstar/README.md) | (composition root, outside spec scope) |

## Notes

The two foundation crates are independent of each other: `ironstar-core` provides domain traits and error types while `ironstar-shared-kernel` provides cross-domain value objects like `UserId` and `OAuthProvider`.

Among the domain crates, `ironstar-workspace` is unique in depending on another domain crate (`ironstar-analytics`), reflecting the workspace aggregate's need to reference analytics types.

The infrastructure layer maintains clean separation from the domain layer: no infrastructure crate depends on any domain crate.
No infrastructure crate depends on another one either.

The binary crate `ironstar` is the sole composition root, depending on the library crates to wire domain logic and infrastructure together behind axum routes and SSE endpoints.
