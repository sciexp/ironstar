//! The Rust gives the same answer as the Lean on every case in `workspace-cases.jsonl`,
//! which `spec/check.sh` compares with what the Lean prints.
//!
//! A case names one of the five kinds of streams and either commands, with what each
//! answered, or events in any order. Both end with the state.

#![allow(clippy::indexing_slicing, clippy::panic, clippy::unwrap_used)]

use chrono::{DateTime, Utc};
use ironstar_analytics::{DatasetRef, SqlQuery};
use ironstar_core::Decider;
use ironstar_workspace::dashboard::{
    ChartDefinitionRef, ChartId, ChartPlacement, DashboardId, GridPosition, TabId, TabInfo,
};
use ironstar_workspace::dashboard::{DashboardTitle, GridSize, TabTitle};
use ironstar_workspace::saved_query::{QueryName, SavedQueryId};
use ironstar_workspace::user_preferences::{Locale, PreferencesId, Theme, UiState};
use ironstar_workspace::workspace::{UserId, Visibility, WorkspaceId, WorkspaceName};
use ironstar_workspace::workspace_preferences::{CatalogUri, LayoutDefaults};
use ironstar_workspace::*;
use serde::Deserialize;
use uuid::Uuid;

type Words = Vec<String>;

#[derive(Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
enum Answer {
    Wrote(Vec<Words>),
    Refused(String),
}

#[derive(Deserialize)]
struct Case {
    kind: String,
    #[serde(default)]
    commands: Vec<Words>,
    #[serde(default)]
    answers: Vec<Answer>,
    #[serde(default)]
    events: Vec<Words>,
    state: Vec<Words>,
}

fn at() -> DateTime<Utc> {
    DateTime::from_timestamp_millis(0).unwrap()
}

/// The identifiers of the Lean are short texts.
fn id(name: &str) -> Uuid {
    let mut bytes = [0; 16];
    bytes[..name.len()].copy_from_slice(name.as_bytes());
    Uuid::from_bytes(bytes)
}

fn name(id: Uuid) -> String {
    String::from_utf8(id.into_bytes().into_iter().filter(|b| *b != 0).collect()).unwrap()
}

fn words(all: &[&str]) -> Words {
    all.iter().map(|w| (*w).to_owned()).collect()
}

fn refs(all: &Words) -> Vec<&str> {
    all.iter().map(String::as_str).collect()
}

/// What the test needs to know of one kind of stream.
struct Kind<C, E, S> {
    command: fn(&[&str]) -> C,
    event: fn(&[&str]) -> E,
    say: fn(&S) -> Vec<Words>,
}

fn same<C, E: PartialEq, S, R: std::fmt::Debug>(
    decider: &Decider<'_, C, S, E, R>,
    kind: &Kind<C, E, S>,
    refusal: fn(&R) -> String,
    case: &Case,
) -> bool {
    let mut state = (decider.initial_state)();
    let answered = case.commands.len() == case.answers.len()
        && case
            .commands
            .iter()
            .zip(&case.answers)
            .all(|(command, answer)| {
                match (
                    (decider.decide)(&(kind.command)(&refs(command)), &state),
                    answer,
                ) {
                    (Ok(events), Answer::Wrote(expected)) => {
                        for event in &events {
                            state = (decider.evolve)(&state, event);
                        }
                        events
                            == expected
                                .iter()
                                .map(|e| (kind.event)(&refs(e)))
                                .collect::<Vec<_>>()
                    }
                    (Err(why), Answer::Refused(expected)) => refusal(&why) == *expected,
                    _ => false,
                }
            });
    for event in &case.events {
        state = (decider.evolve)(&state, &(kind.event)(&refs(event)));
    }
    answered && (kind.say)(&state) == case.state
}

fn visibility(word: &str) -> Visibility {
    match word {
        "public" => Visibility::Public,
        "private" => Visibility::Private,
        _ => panic!("{word}"),
    }
}

fn say_visibility(v: Visibility) -> &'static str {
    match v {
        Visibility::Public => "public",
        Visibility::Private => "private",
    }
}

const WORKSPACE: Kind<WorkspaceCommand, WorkspaceEvent, WorkspaceState> = Kind {
    command: |w| {
        let workspace_id = WorkspaceId::from_uuid(id("w"));
        match w {
            ["create", name, owner, v] => WorkspaceCommand::Create {
                workspace_id,
                name: (*name).to_owned(),
                owner_id: UserId::from_uuid(id(owner)),
                visibility: visibility(v),
                created_at: at(),
            },
            ["rename", name] => WorkspaceCommand::Rename {
                workspace_id,
                new_name: (*name).to_owned(),
                renamed_at: at(),
            },
            ["setVisibility", v] => WorkspaceCommand::SetVisibility {
                workspace_id,
                visibility: visibility(v),
                changed_at: at(),
            },
            _ => panic!("{w:?}"),
        }
    },
    event: |w| {
        let workspace_id = WorkspaceId::from_uuid(id("w"));
        let name = |n: &str| WorkspaceName::new(n).unwrap();
        match w {
            ["created", n, owner, v] => WorkspaceEvent::Created {
                workspace_id,
                name: name(n),
                owner_id: UserId::from_uuid(id(owner)),
                visibility: visibility(v),
                created_at: at(),
            },
            ["renamed", old, new] => WorkspaceEvent::Renamed {
                workspace_id,
                old_name: name(old),
                new_name: name(new),
                renamed_at: at(),
            },
            ["visibilityChanged", old, new] => WorkspaceEvent::VisibilityChanged {
                workspace_id,
                old_visibility: visibility(old),
                new_visibility: visibility(new),
                changed_at: at(),
            },
            _ => panic!("{w:?}"),
        }
    },
    say: |s| match s.status {
        WorkspaceStatus::NotCreated => {
            assert!(
                s.name.is_none() && s.visibility.is_none() && s.owner_id.is_none(),
                "{s:?}"
            );
            vec![]
        }
        WorkspaceStatus::Active => vec![words(&[
            s.name.as_ref().unwrap().as_str(),
            &name(s.owner_id.unwrap().into_inner()),
            say_visibility(s.visibility.unwrap()),
        ])],
    },
};

const WORKSPACE_PREFERENCES: Kind<
    WorkspacePreferencesCommand,
    WorkspacePreferencesEvent,
    WorkspacePreferencesState,
> = Kind {
    command: |w| {
        let workspace_id = WorkspaceId::from_uuid(id("w"));
        match w {
            ["initialize"] => WorkspacePreferencesCommand::InitializeWorkspacePreferences {
                workspace_id,
                initialized_at: at(),
            },
            ["setDefaultCatalog", uri] => WorkspacePreferencesCommand::SetDefaultCatalog {
                workspace_id,
                catalog_uri: CatalogUri::new(*uri).unwrap(),
                set_at: at(),
            },
            ["clearDefaultCatalog"] => WorkspacePreferencesCommand::ClearDefaultCatalog {
                workspace_id,
                cleared_at: at(),
            },
            ["updateLayoutDefaults", layout] => WorkspacePreferencesCommand::UpdateLayoutDefaults {
                workspace_id,
                layout_defaults: LayoutDefaults::new(*layout),
                updated_at: at(),
            },
            _ => panic!("{w:?}"),
        }
    },
    event: |w| {
        let workspace_id = WorkspaceId::from_uuid(id("w"));
        match w {
            ["initialized"] => WorkspacePreferencesEvent::WorkspacePreferencesInitialized {
                workspace_id,
                initialized_at: at(),
            },
            ["defaultCatalogSet", uri] => WorkspacePreferencesEvent::DefaultCatalogSet {
                workspace_id,
                catalog_uri: CatalogUri::new(*uri).unwrap(),
                set_at: at(),
            },
            ["defaultCatalogCleared"] => WorkspacePreferencesEvent::DefaultCatalogCleared {
                workspace_id,
                cleared_at: at(),
            },
            ["layoutDefaultsUpdated", layout] => WorkspacePreferencesEvent::LayoutDefaultsUpdated {
                workspace_id,
                layout_defaults: LayoutDefaults::new(*layout),
                updated_at: at(),
            },
            _ => panic!("{w:?}"),
        }
    },
    say: |s| match s {
        WorkspacePreferencesState::NotInitialized => vec![],
        WorkspacePreferencesState::Initialized {
            default_catalog,
            layout_defaults,
            ..
        } => vec![
            default_catalog
                .iter()
                .map(|c| c.as_str().to_owned())
                .collect(),
            words(&[layout_defaults.as_str()]),
        ],
    },
};

fn placement(w: &[&str]) -> ChartPlacement {
    let [chart, definition, row, col, width, height, tab @ ..] = w else {
        panic!("{w:?}")
    };
    let number = |t: &str| t.parse().unwrap();
    ChartPlacement {
        chart_id: ChartId::from_uuid(id(chart)),
        chart_def_ref: ChartDefinitionRef {
            ref_id: (*definition).to_owned(),
            chart_type_hint: None,
        },
        position: GridPosition {
            row: number(row),
            col: number(col),
        },
        size: GridSize::new(number(width), number(height)).unwrap(),
        tab_id: tab.first().map(|t| TabId::from_uuid(id(t))),
    }
}

const DASHBOARD: Kind<DashboardCommand, DashboardEvent, DashboardState> = Kind {
    command: |w| {
        let dashboard_id = DashboardId::from_uuid(id("d"));
        match w {
            ["create", workspace, name] => DashboardCommand::CreateDashboard {
                dashboard_id,
                workspace_id: WorkspaceId::from_uuid(id(workspace)),
                name: DashboardTitle::new(*name).unwrap(),
                created_at: at(),
            },
            ["rename", name] => DashboardCommand::RenameDashboard {
                dashboard_id,
                name: DashboardTitle::new(*name).unwrap(),
                renamed_at: at(),
            },
            ["addChart", rest @ ..] => DashboardCommand::AddChart {
                dashboard_id,
                placement: placement(rest),
                added_at: at(),
            },
            ["removeChart", chart] => DashboardCommand::RemoveChart {
                dashboard_id,
                chart_id: ChartId::from_uuid(id(chart)),
                removed_at: at(),
            },
            ["addTab", tab, name] => DashboardCommand::AddTab {
                dashboard_id,
                tab_info: TabInfo {
                    tab_id: TabId::from_uuid(id(tab)),
                    name: TabTitle::new(*name).unwrap(),
                },
                added_at: at(),
            },
            ["removeTab", tab] => DashboardCommand::RemoveTab {
                dashboard_id,
                tab_id: TabId::from_uuid(id(tab)),
                removed_at: at(),
            },
            ["moveChartToTab", chart, tab] => DashboardCommand::MoveChartToTab {
                dashboard_id,
                chart_id: ChartId::from_uuid(id(chart)),
                tab_id: TabId::from_uuid(id(tab)),
                moved_at: at(),
            },
            _ => panic!("{w:?}"),
        }
    },
    event: |w| {
        let dashboard_id = DashboardId::from_uuid(id("d"));
        match w {
            ["created", workspace, name] => DashboardEvent::DashboardCreated {
                dashboard_id,
                workspace_id: WorkspaceId::from_uuid(id(workspace)),
                name: DashboardTitle::new(*name).unwrap(),
                created_at: at(),
            },
            ["renamed", name] => DashboardEvent::DashboardRenamed {
                dashboard_id,
                name: DashboardTitle::new(*name).unwrap(),
                renamed_at: at(),
            },
            ["chartAdded", rest @ ..] => DashboardEvent::ChartAdded {
                dashboard_id,
                placement: placement(rest),
                added_at: at(),
            },
            ["chartRemoved", chart] => DashboardEvent::ChartRemoved {
                dashboard_id,
                chart_id: ChartId::from_uuid(id(chart)),
                removed_at: at(),
            },
            ["tabAdded", tab, name] => DashboardEvent::TabAdded {
                dashboard_id,
                tab_info: TabInfo {
                    tab_id: TabId::from_uuid(id(tab)),
                    name: TabTitle::new(*name).unwrap(),
                },
                added_at: at(),
            },
            ["tabRemoved", tab] => DashboardEvent::TabRemoved {
                dashboard_id,
                tab_id: TabId::from_uuid(id(tab)),
                removed_at: at(),
            },
            ["chartMovedToTab", chart, tab] => DashboardEvent::ChartMovedToTab {
                dashboard_id,
                chart_id: ChartId::from_uuid(id(chart)),
                tab_id: TabId::from_uuid(id(tab)),
                moved_at: at(),
            },
            _ => panic!("{w:?}"),
        }
    },
    say: |s| match s {
        DashboardState::NoDashboard => vec![],
        DashboardState::DashboardExists {
            workspace_id,
            name: title,
            placements,
            tabs,
            ..
        } => {
            let mut said = vec![words(&[&name(workspace_id.into_inner()), title.as_str()])];
            said.extend(placements.iter().map(|p| {
                let mut line = vec![
                    "chart".to_owned(),
                    name(p.chart_id.into_inner()),
                    p.chart_def_ref.ref_id.clone(),
                ];
                line.extend(
                    [
                        p.position.row,
                        p.position.col,
                        p.size.width(),
                        p.size.height(),
                    ]
                    .map(|n| n.to_string()),
                );
                line.extend(p.tab_id.map(|t| name(t.into_inner())));
                line
            }));
            said.extend(
                tabs.iter()
                    .map(|t| words(&["tab", &name(t.tab_id.into_inner()), t.name.as_str()])),
            );
            said
        }
    },
};

const SAVED_QUERY: Kind<SavedQueryCommand, SavedQueryEvent, SavedQueryState> = Kind {
    command: |w| {
        let query_id = SavedQueryId::from_uuid(id("q"));
        match w {
            ["save", workspace, name, sql, dataset] => SavedQueryCommand::SaveQuery {
                query_id,
                workspace_id: WorkspaceId::from_uuid(id(workspace)),
                name: QueryName::new(*name).unwrap(),
                sql: SqlQuery::new(*sql).unwrap(),
                dataset_ref: DatasetRef::new(*dataset).unwrap(),
                saved_at: at(),
            },
            ["delete"] => SavedQueryCommand::DeleteQuery {
                query_id,
                deleted_at: at(),
            },
            ["rename", name] => SavedQueryCommand::RenameQuery {
                query_id,
                name: QueryName::new(*name).unwrap(),
                renamed_at: at(),
            },
            ["updateSql", sql] => SavedQueryCommand::UpdateQuerySql {
                query_id,
                sql: SqlQuery::new(*sql).unwrap(),
                updated_at: at(),
            },
            ["updateDataset", dataset] => SavedQueryCommand::UpdateDatasetRef {
                query_id,
                dataset_ref: DatasetRef::new(*dataset).unwrap(),
                updated_at: at(),
            },
            _ => panic!("{w:?}"),
        }
    },
    event: |w| {
        let query_id = SavedQueryId::from_uuid(id("q"));
        match w {
            ["saved", workspace, name, sql, dataset] => SavedQueryEvent::QuerySaved {
                query_id,
                workspace_id: WorkspaceId::from_uuid(id(workspace)),
                name: QueryName::new(*name).unwrap(),
                sql: SqlQuery::new(*sql).unwrap(),
                dataset_ref: DatasetRef::new(*dataset).unwrap(),
                saved_at: at(),
            },
            ["deleted"] => SavedQueryEvent::QueryDeleted {
                query_id,
                deleted_at: at(),
            },
            ["renamed", name] => SavedQueryEvent::QueryRenamed {
                query_id,
                name: QueryName::new(*name).unwrap(),
                renamed_at: at(),
            },
            ["sqlUpdated", sql] => SavedQueryEvent::QuerySqlUpdated {
                query_id,
                sql: SqlQuery::new(*sql).unwrap(),
                updated_at: at(),
            },
            ["datasetUpdated", dataset] => SavedQueryEvent::DatasetRefUpdated {
                query_id,
                dataset_ref: DatasetRef::new(*dataset).unwrap(),
                updated_at: at(),
            },
            _ => panic!("{w:?}"),
        }
    },
    say: |s| match s {
        SavedQueryState::NoQuery => vec![],
        SavedQueryState::QueryExists {
            workspace_id,
            name: title,
            sql,
            dataset_ref,
            ..
        } => {
            vec![words(&[
                &name(workspace_id.into_inner()),
                title.as_str(),
                sql.as_str(),
                dataset_ref.as_str(),
            ])]
        }
    },
};

fn theme(word: &str) -> Theme {
    match word {
        "light" => Theme::Light,
        "dark" => Theme::Dark,
        "system" => Theme::System,
        _ => panic!("{word}"),
    }
}

const USER_PREFERENCES: Kind<UserPreferencesCommand, UserPreferencesEvent, UserPreferencesState> =
    Kind {
        command: |w| {
            let user_id = UserId::from_uuid(id("u"));
            match w {
                ["initialize"] => UserPreferencesCommand::InitializePreferences {
                    preferences_id: PreferencesId::from_uuid(id("p")),
                    user_id,
                    initialized_at: at(),
                },
                ["setTheme", t] => UserPreferencesCommand::SetTheme {
                    user_id,
                    theme: theme(t),
                    set_at: at(),
                },
                ["setLocale", l] => UserPreferencesCommand::SetLocale {
                    user_id,
                    locale: Locale::new(*l).unwrap(),
                    set_at: at(),
                },
                ["updateUiState", s] => UserPreferencesCommand::UpdateUiState {
                    user_id,
                    ui_state: UiState::new(*s),
                    updated_at: at(),
                },
                _ => panic!("{w:?}"),
            }
        },
        event: |w| {
            let user_id = UserId::from_uuid(id("u"));
            match w {
                ["initialized"] => UserPreferencesEvent::PreferencesInitialized {
                    preferences_id: PreferencesId::from_uuid(id("p")),
                    user_id,
                    initialized_at: at(),
                },
                ["themeSet", t] => UserPreferencesEvent::ThemeSet {
                    user_id,
                    theme: theme(t),
                    set_at: at(),
                },
                ["localeSet", l] => UserPreferencesEvent::LocaleSet {
                    user_id,
                    locale: Locale::new(*l).unwrap(),
                    set_at: at(),
                },
                ["uiStateUpdated", s] => UserPreferencesEvent::UiStateUpdated {
                    user_id,
                    ui_state: UiState::new(*s),
                    updated_at: at(),
                },
                _ => panic!("{w:?}"),
            }
        },
        say: |s| match s {
            UserPreferencesState::NotInitialized => vec![],
            UserPreferencesState::Initialized {
                theme,
                locale,
                ui_state,
                ..
            } => {
                let theme = match theme {
                    Theme::Light => "light",
                    Theme::Dark => "dark",
                    Theme::System => "system",
                };
                vec![words(&[theme, locale.as_str(), ui_state.as_str()])]
            }
        },
    };

#[test]
fn answers_as_the_lean() {
    let mut different = Vec::new();
    let mut compared = 0;
    for line in include_str!("workspace-cases.jsonl").lines() {
        compared += 1;
        let case: Case = serde_json::from_str(line).unwrap();
        let same = match case.kind.as_str() {
            "workspace" => same(
                &workspace_decider(),
                &WORKSPACE,
                |e| kind_name(e.kind()),
                &case,
            ),
            "workspacePreferences" => same(
                &workspace_preferences_decider(),
                &WORKSPACE_PREFERENCES,
                |e| kind_name(e.kind()),
                &case,
            ),
            "dashboard" => same(
                &dashboard_decider(),
                &DASHBOARD,
                |e| kind_name(e.kind()),
                &case,
            ),
            "savedQuery" => same(
                &saved_query_decider(),
                &SAVED_QUERY,
                |e| kind_name(e.kind()),
                &case,
            ),
            "userPreferences" => same(
                &user_preferences_decider(),
                &USER_PREFERENCES,
                |e| kind_name(e.kind()),
                &case,
            ),
            other => panic!("{other}"),
        };
        if !same {
            different.push(line);
        }
    }
    assert!(compared > 1000, "only {compared} cases");
    assert!(
        different.is_empty(),
        "{} of {compared} differ, first: {:#?}",
        different.len(),
        &different[..different.len().min(9)]
    );
}

/// `InvalidName("…")` is `InvalidName`.
fn kind_name(kind: &impl std::fmt::Debug) -> String {
    let said = format!("{kind:?}");
    said.split('(').next().unwrap_or_default().to_owned()
}

/// The longest text that is taken, and what is left of blanks around it.
#[test]
fn short_texts_as_the_lean() {
    #[derive(Deserialize)]
    struct Text {
        kind: String,
        typed: String,
        text: Option<String>,
    }
    let mut compared = 0;
    for line in include_str!("name-cases.jsonl").lines() {
        let Text { kind, typed, text } = serde_json::from_str(line).unwrap();
        let ours = match kind.as_str() {
            "workspace" => WorkspaceName::new(typed.clone())
                .ok()
                .map(|t| t.as_str().to_owned()),
            "dashboard" => DashboardTitle::new(typed.clone())
                .ok()
                .map(|t| t.as_str().to_owned()),
            "tab" => TabTitle::new(typed.clone())
                .ok()
                .map(|t| t.as_str().to_owned()),
            "query" => QueryName::new(typed.clone())
                .ok()
                .map(|t| t.as_str().to_owned()),
            "locale" => Locale::new(typed.clone())
                .ok()
                .map(|t| t.as_str().to_owned()),
            other => panic!("{other}"),
        };
        assert_eq!(ours, text, "{kind}: {typed:?}");
        compared += 1;
    }
    assert!(compared >= 30, "only {compared} cases");
}
