//! What workspaces, dashboards, saved queries and preferences show.

mod queries;

pub use queries::{
    query_dashboard_layout, query_saved_query_list, query_user_preferences,
    query_visible_workspaces, query_workspace_list,
};
