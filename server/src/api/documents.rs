use axum::{
    extract::{Multipart, State},
    http::StatusCode,
    Json,
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    audit::{self, Target},
    auth::Auth,
    error::{ok, ApiError, ApiResult},
    models::{doc_select, Access, DocRow, DOC_COLUMNS, DOC_FROM},
    perm::{descendant_ids, find_doc, load_collection, load_doc, readable_collection_ids, readable_collection_ids_all_teams},
    util::new_url_id,
    AppState,
};

/// Visibility clause. Binds: $1 user id, $2 team id, $3 readable collection ids.
/// Documents visible to the user: readable collections ($3, of workspace $2 or of the workspaces in
/// $2 when `many_teams`), their own collection-less drafts, published ones or their own.
/// A key limited to some collections doesn't see collection-less documents.
pub(crate) fn access_sql(auth: &Auth, many_teams: bool) -> String {
    let team = if many_teams { "d.team_id = ANY($2)" } else { "d.team_id = $2" };
    // documents shared with the user count too, except for keys limited to some collections
    let own = if auth.key.as_ref().is_some_and(|k| k.collections.is_some()) {
        ""
    } else {
        " OR (d.collection_id IS NULL AND d.created_by = $1) OR (d.published_at IS NOT NULL AND document_grant(d.id, $1) IS NOT NULL)"
    };
    format!("{team} AND d.deleted_at IS NULL AND (d.collection_id = ANY($3){own}) AND (d.published_at IS NOT NULL OR d.created_by = $1)")
}

/// Drops documents outside the collections an API key is limited to.
pub(crate) fn key_visible(auth: &Auth, docs: Vec<DocRow>) -> Vec<DocRow> {
    match auth.key.as_ref().filter(|k| k.collections.is_some()) {
        Some(k) => docs.into_iter().filter(|d| d.collection_id.is_some_and(|c| k.allows_collection(c))).collect(),
        None => docs,
    }
}

fn page(limit: Option<i64>, offset: Option<i64>) -> (i64, i64) {
    (limit.unwrap_or(25).clamp(1, 100), offset.unwrap_or(0).max(0))
}

// ---------------------------------------------------------------------------
// listing
// ---------------------------------------------------------------------------

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ListReq {
    collection_id: Option<Uuid>,
    parent_document_id: Option<Uuid>,
    user_id: Option<Uuid>,
    sort: Option<String>,
    direction: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}

pub async fn list(State(st): State<AppState>, auth: Auth, Json(b): Json<ListReq>) -> ApiResult<Json<Value>> {
    let ids = readable_collection_ids(&st.db, &auth).await?;
    let col = match b.sort.as_deref() {
        Some("title") => "d.title",
        Some("createdAt") => "d.created_at",
        Some("publishedAt") => "d.published_at",
        Some("index") => "d.position",
        _ => "d.updated_at",
    };
    let dir = if b.direction.as_deref() == Some("ASC") { "ASC" } else { "DESC" };
    let (limit, offset) = page(b.limit, b.offset);
    let access = access_sql(&auth, false);
    let sql = format!(
        "{} WHERE {access} AND d.archived_at IS NULL AND d.published_at IS NOT NULL AND d.template = false \
         AND ($4::uuid IS NULL OR d.collection_id = $4) AND ($5::uuid IS NULL OR d.parent_document_id = $5) \
         AND ($6::uuid IS NULL OR d.created_by = $6) ORDER BY {col} {dir}, d.id LIMIT $7 OFFSET $8",
        doc_select()
    );
    let docs: Vec<DocRow> = sqlx::query_as(&sql)
        .bind(auth.user.id)
        .bind(auth.team()?)
        .bind(&ids)
        .bind(b.collection_id)
        .bind(b.parent_document_id)
        .bind(b.user_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&st.db)
        .await?;
    ok(docs)
}

#[derive(Deserialize, Default)]
pub struct PageReq {
    limit: Option<i64>,
    offset: Option<i64>,
}

pub async fn drafts(State(st): State<AppState>, auth: Auth, Json(b): Json<PageReq>) -> ApiResult<Json<Value>> {
    let (limit, offset) = page(b.limit, b.offset);
    let sql = format!(
        "{} WHERE d.team_id = $2 AND d.created_by = $1 AND d.published_at IS NULL AND d.deleted_at IS NULL \
         AND d.template = false ORDER BY d.updated_at DESC LIMIT $3 OFFSET $4",
        doc_select()
    );
    let docs: Vec<DocRow> = sqlx::query_as(&sql)
        .bind(auth.user.id)
        .bind(auth.team()?)
        .bind(limit)
        .bind(offset)
        .fetch_all(&st.db)
        .await?;
    ok(key_visible(&auth, docs))
}

/// A document in a list, without its text
pub(crate) fn summary(d: &DocRow) -> Value {
    json!({
        "id": d.id,
        "urlId": d.url_id,
        "title": d.title,
        "emoji": d.emoji,
        "collectionId": d.collection_id,
        "updatedAt": d.updated_at,
        "updatedByName": d.updated_by_name,
    })
}

#[derive(Deserialize)]
pub struct IdOnlyReq {
    id: String,
}

/// The documents that link to or mention a document (backlinks), among those the user can read
pub async fn backlinks(State(st): State<AppState>, auth: Auth, Json(b): Json<IdOnlyReq>) -> ApiResult<Json<Value>> {
    let (d, _) = load_doc(&st.db, &auth, &b.id, Access::Read).await?;
    let ids = readable_collection_ids(&st.db, &auth).await?;
    let access = access_sql(&auth, false);
    let sql = format!(
        "SELECT {DOC_COLUMNS} {DOC_FROM} JOIN document_links l ON l.source_id = d.id AND l.target_id = $4 \
         WHERE {access} AND d.archived_at IS NULL AND d.published_at IS NOT NULL AND d.template = false \
         ORDER BY d.updated_at DESC LIMIT 100"
    );
    let docs: Vec<DocRow> = sqlx::query_as(&sql)
        .bind(auth.user.id)
        .bind(d.team_id)
        .bind(&ids)
        .bind(d.id)
        .fetch_all(&st.db)
        .await?;
    let out: Vec<Value> = key_visible(&auth, docs).iter().map(summary).collect();
    ok(out)
}

pub async fn viewed(State(st): State<AppState>, auth: Auth, Json(b): Json<PageReq>) -> ApiResult<Json<Value>> {
    let ids = readable_collection_ids(&st.db, &auth).await?;
    let (limit, offset) = page(b.limit, b.offset);
    let access = access_sql(&auth, false);
    let sql = format!(
        "SELECT {DOC_COLUMNS} {DOC_FROM} JOIN views v ON v.document_id = d.id AND v.user_id = $1 \
         WHERE {access} AND d.archived_at IS NULL AND d.template = false ORDER BY v.last_viewed_at DESC LIMIT $4 OFFSET $5"
    );
    let docs: Vec<DocRow> = sqlx::query_as(&sql)
        .bind(auth.user.id)
        .bind(auth.team()?)
        .bind(&ids)
        .bind(limit)
        .bind(offset)
        .fetch_all(&st.db)
        .await?;
    ok(docs)
}

pub async fn archived(State(st): State<AppState>, auth: Auth, Json(b): Json<PageReq>) -> ApiResult<Json<Value>> {
    let ids = readable_collection_ids(&st.db, &auth).await?;
    let (limit, offset) = page(b.limit, b.offset);
    let access = access_sql(&auth, false);
    let sql = format!(
        "{} WHERE {access} AND d.archived_at IS NOT NULL ORDER BY d.archived_at DESC LIMIT $4 OFFSET $5",
        doc_select()
    );
    let docs: Vec<DocRow> = sqlx::query_as(&sql)
        .bind(auth.user.id)
        .bind(auth.team()?)
        .bind(&ids)
        .bind(limit)
        .bind(offset)
        .fetch_all(&st.db)
        .await?;
    ok(docs)
}

pub async fn deleted(State(st): State<AppState>, auth: Auth, Json(b): Json<PageReq>) -> ApiResult<Json<Value>> {
    let (limit, offset) = page(b.limit, b.offset);
    let sql = format!(
        "{} WHERE d.team_id = $2 AND d.deleted_at IS NOT NULL AND (d.created_by = $1 OR $3) \
         ORDER BY d.deleted_at DESC LIMIT $4 OFFSET $5",
        doc_select()
    );
    let docs: Vec<DocRow> = sqlx::query_as(&sql)
        .bind(auth.user.id)
        .bind(auth.team()?)
        .bind(auth.is_admin())
        .bind(limit)
        .bind(offset)
        .fetch_all(&st.db)
        .await?;
    ok(key_visible(&auth, docs))
}

pub async fn templates(State(st): State<AppState>, auth: Auth) -> ApiResult<Json<Value>> {
    let ids = readable_collection_ids(&st.db, &auth).await?;
    let sql = format!(
        "{} WHERE d.team_id = $2 AND d.deleted_at IS NULL AND d.template = true AND d.archived_at IS NULL \
         AND (d.collection_id = ANY($3) OR d.collection_id IS NULL) AND (d.published_at IS NOT NULL OR d.created_by = $1) \
         ORDER BY d.title",
        doc_select()
    );
    let docs: Vec<DocRow> = sqlx::query_as(&sql)
        .bind(auth.user.id)
        .bind(auth.team()?)
        .bind(&ids)
        .fetch_all(&st.db)
        .await?;
    ok(key_visible(&auth, docs))
}

// ---------------------------------------------------------------------------
// info
// ---------------------------------------------------------------------------

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct DocLink {
    id: Uuid,
    url_id: String,
    title: String,
    emoji: Option<String>,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct CollectionLink {
    id: Uuid,
    url_id: String,
    name: String,
    color: String,
    icon: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InfoReq {
    id: Option<String>,
    share_id: Option<String>,
    /// a link preview: not counted as a view
    #[serde(default)]
    preview: bool,
}

async fn doc_path(db: &PgPool, id: Uuid) -> ApiResult<Vec<DocLink>> {
    Ok(sqlx::query_as(
        "WITH RECURSIVE anc AS ( \
            SELECT id, parent_document_id, title, url_id, emoji, 0 AS depth FROM documents WHERE id = $1 \
            UNION ALL SELECT d.id, d.parent_document_id, d.title, d.url_id, d.emoji, anc.depth + 1 \
            FROM documents d JOIN anc ON d.id = anc.parent_document_id WHERE anc.depth < 50) \
         SELECT id, url_id, title, emoji FROM anc WHERE depth > 0 ORDER BY depth DESC",
    )
    .bind(id)
    .fetch_all(db)
    .await?)
}

async fn doc_children(db: &PgPool, id: Uuid) -> ApiResult<Vec<DocLink>> {
    Ok(sqlx::query_as(
        "SELECT id, url_id, title, emoji FROM documents WHERE parent_document_id = $1 AND published_at IS NOT NULL \
         AND deleted_at IS NULL AND archived_at IS NULL ORDER BY position, title",
    )
    .bind(id)
    .fetch_all(db)
    .await?)
}

async fn collection_link(db: &PgPool, id: Option<Uuid>) -> ApiResult<Option<CollectionLink>> {
    match id {
        Some(id) => Ok(sqlx::query_as("SELECT id, url_id, name, color, icon FROM collections WHERE id = $1")
            .bind(id)
            .fetch_optional(db)
            .await?),
        None => Ok(None),
    }
}

pub async fn info(State(st): State<AppState>, auth: Option<Auth>, Json(b): Json<InfoReq>) -> ApiResult<Json<Value>> {
    if let Some(share_id) = &b.share_id {
        let gone = || ApiError::not_found("This link is no longer valid");
        let share = crate::api::shares::public_share(&st, share_id).await?.ok_or_else(gone)?;
        let member = crate::api::shares::check_audience(&st, auth.as_ref(), &share).await?;
        // the documents of the link besides its root: the nested ones when the link includes them, or
        // all those of the collection for a link to a collection
        let tree = match (&share.document, &share.collection) {
            (Some(root), _) if share.include_children => crate::api::shares::shared_descendants(&st, root.id).await?,
            (None, Some(c)) => crate::api::shares::collection_documents(&st, c.id).await?,
            _ => vec![],
        };
        // the root, or a document of the tree; None: the home page of a link to a collection
        let d = match b.id.as_deref().filter(|id| !id.is_empty()) {
            None => share.document.clone(),
            Some(id) => {
                let node = tree.iter().find(|n| n.url_id == id || n.id.to_string() == id).ok_or_else(gone)?;
                Some(find_doc(&st.db, Uuid::nil(), &node.id.to_string()).await?)
            }
        };
        // opens by members of the workspace (the author checking the link) are not counted
        if !member && !b.preview {
            sqlx::query("UPDATE shares SET views = views + 1, last_accessed_at = now() WHERE id = $1")
                .bind(share.id)
                .execute(&st.db)
                .await?;
            // links for the organization: who read it is known (Share → the link)
            if let (Some(a), "organization", Some(d)) = (&auth, share.audience.as_str(), &d) {
                sqlx::query(
                    "INSERT INTO views (user_id, document_id, count, last_viewed_at) VALUES ($1, $2, 1, now()) \
                     ON CONFLICT (user_id, document_id) DO UPDATE SET count = views.count + 1, last_viewed_at = now()",
                )
                .bind(a.user.id)
                .bind(d.id)
                .execute(&st.db)
                .await?;
            }
        }
        let document = d.map(|d| {
            let mut document = serde_json::to_value(&d).unwrap_or_default();
            if !share.show_last_updated {
                for k in ["updatedAt", "updatedBy", "updatedByName", "updatedByColor"] {
                    document.as_object_mut().map(|o| o.remove(k));
                }
            }
            document
        });
        let node = |id: Uuid, url_id: &str, parent: Option<Uuid>, title: &str, emoji: &Option<String>| {
            json!({ "id": id, "urlId": url_id, "parentDocumentId": parent, "title": title, "emoji": emoji })
        };
        let mut nodes: Vec<Value> = vec![];
        if let Some(root) = &share.document {
            nodes.push(node(root.id, &root.url_id, None, &root.title, &root.emoji));
        }
        nodes.extend(tree.iter().map(|n| node(n.id, &n.url_id, n.parent_document_id, &n.title, &n.emoji)));
        let listed = share.include_children || share.collection.is_some();
        // a link to a collection: only what its home page shows
        let collection = share.collection.as_ref().map(|c| {
            json!({ "id": c.id, "name": c.name, "description": c.description, "color": c.color, "icon": c.icon })
        });
        return ok(json!({
            "document": document,
            "access": "read",
            "share": {
                "id": share.id,
                "urlId": share.url_id,
                "includeChildDocuments": share.include_children,
                "allowIndexing": share.allow_indexing,
                "showLastUpdated": share.show_last_updated,
                "audience": share.audience,
                "rootId": share.document.as_ref().map(|r| r.id),
                "collectionId": share.collection.as_ref().map(|c| c.id),
            },
            "team": { "name": share.team_name },
            "tree": if listed { json!(nodes) } else { json!([]) },
            "path": [],
            "children": [],
            "collection": collection,
        }));
    }

    let auth = auth.ok_or_else(ApiError::unauthorized)?;
    let id = b.id.ok_or_else(|| ApiError::bad_request("id is required"))?;
    let (d, a) = load_doc(&st.db, &auth, &id, Access::Read).await?;
    if !b.preview {
        sqlx::query(
            "INSERT INTO views (user_id, document_id, count, last_viewed_at) VALUES ($1, $2, 1, now()) \
             ON CONFLICT (user_id, document_id) DO UPDATE SET count = views.count + 1, last_viewed_at = now()",
        )
        .bind(auth.user.id)
        .bind(d.id)
        .execute(&st.db)
        .await?;
    }
    let path = doc_path(&st.db, d.id).await?;
    let children = doc_children(&st.db, d.id).await?;
    let collection = collection_link(&st.db, d.collection_id).await?;
    let public_since = crate::api::shares::public_since(&st, &d).await?;
    ok(json!({
        "document": d,
        "access": a.as_str(),
        "publicSince": public_since.as_ref().map(|(at, _)| at),
        "shareAudience": public_since.map(|(_, audience)| audience),
        "collection": collection,
        "path": path,
        "children": children,
    }))
}

// ---------------------------------------------------------------------------
// create / update
// ---------------------------------------------------------------------------

/// Saves the current text in the history; true when a new revision was created (a new editing
/// session) rather than the last one of the same person updated.
async fn save_revision(db: &PgPool, d: &DocRow, user_id: Uuid) -> ApiResult<bool> {
    let last: Option<(Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, user_id, created_at FROM revisions WHERE document_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(d.id)
    .fetch_optional(db)
    .await?;
    if let Some((rid, uid, at)) = last {
        if uid == user_id && Utc::now() - at < Duration::minutes(5) {
            sqlx::query("UPDATE revisions SET title = $2, text = $3, emoji = $4 WHERE id = $1")
                .bind(rid)
                .bind(&d.title)
                .bind(&d.text)
                .bind(&d.emoji)
                .execute(db)
                .await?;
            return Ok(false);
        }
    }
    sqlx::query("INSERT INTO revisions (id, document_id, user_id, title, text, emoji) VALUES ($1, $2, $3, $4, $5, $6)")
        .bind(Uuid::new_v4())
        .bind(d.id)
        .bind(user_id)
        .bind(&d.title)
        .bind(&d.text)
        .bind(&d.emoji)
        .execute(db)
        .await?;
    Ok(true)
}

const MONTHS_IT: [&str; 12] = [
    "gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre",
];

/// Replaces the template variables {date}, {time}, {datetime} and {author}, as in Outline, with the
/// formats the web app uses for the user's language (see `replaceTemplateVariables` in web/src/templates.js).
pub fn replace_template_variables(text: &str, author: &str, language: Option<&str>, now: chrono::NaiveDateTime) -> String {
    use chrono::{Datelike, Timelike};
    let (date, time, datetime) = if language == Some("it") {
        let date = format!("{} {} {}", now.day(), MONTHS_IT[now.month0() as usize], now.year());
        let time = format!("{:02}:{:02}", now.hour(), now.minute());
        let datetime = format!("{date} alle ore {time}");
        (date, time, datetime)
    } else {
        let date = now.format("%B %-d, %Y").to_string();
        let time = now.format("%-I:%M %p").to_string();
        let datetime = format!("{date} at {time}");
        (date, time, datetime)
    };
    text.replace("{date}", &date)
        .replace("{time}", &time)
        .replace("{datetime}", &datetime)
        .replace("{author}", author)
}

pub struct NewDoc {
    pub title: String,
    pub text: String,
    pub emoji: Option<String>,
    pub collection_id: Option<String>,
    pub parent_document_id: Option<String>,
    pub publish: bool,
    pub template: bool,
    pub template_id: Option<String>,
}

pub async fn create_doc(st: &AppState, auth: &Auth, n: NewDoc) -> ApiResult<DocRow> {
    auth.require_writer()?;
    let mut team = auth.team()?;
    let mut collection_id: Option<Uuid> = None;
    let mut parent_id: Option<Uuid> = None;
    if let Some(p) = n.parent_document_id.as_deref().filter(|s| !s.is_empty()) {
        let (pd, _) = load_doc(&st.db, auth, p, Access::Write).await?;
        if pd.collection_id.is_none() || pd.published_at.is_none() {
            return Err(ApiError::bad_request("Nested documents can only be created inside published documents"));
        }
        parent_id = Some(pd.id);
        collection_id = pd.collection_id;
        team = pd.team_id;
    } else if let Some(c) = n.collection_id.as_deref().filter(|s| !s.is_empty()) {
        let (c, _) = load_collection(&st.db, auth, c, Access::Write).await?;
        collection_id = Some(c.id);
        team = c.team_id;
    }

    let (mut title, mut text, mut emoji) = (n.title, n.text, n.emoji.filter(|e| !e.is_empty()));
    if let Some(tid) = n.template_id.as_deref().filter(|s| !s.is_empty()) {
        let (t, _) = load_doc(&st.db, auth, tid, Access::Read).await?;
        if !t.template {
            return Err(ApiError::bad_request("Not a template"));
        }
        let now = chrono::Local::now().naive_local();
        let lang = auth.user.language.as_deref();
        if title.trim().is_empty() {
            title = replace_template_variables(&t.title, &auth.user.name, lang, now);
        }
        text = replace_template_variables(&t.text, &auth.user.name, lang, now);
        if emoji.is_none() {
            emoji = t.emoji.clone();
        }
    }
    let publish = n.publish || n.template;
    if publish && collection_id.is_none() && !n.template {
        return Err(ApiError::bad_request("Choose a collection to publish this document in"));
    }

    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO documents (id, url_id, team_id, collection_id, parent_document_id, title, emoji, text, template, \
         created_by, updated_by, published_at, position) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $10, CASE WHEN $11 THEN now() ELSE NULL END, extract(epoch from now())::float8)",
    )
    .bind(id)
    .bind(new_url_id())
    .bind(team)
    .bind(collection_id)
    .bind(parent_id)
    .bind(title.trim())
    .bind(&emoji)
    .bind(&text)
    .bind(n.template)
    .bind(auth.user.id)
    .bind(publish)
    .execute(&st.db)
    .await?;
    let d = find_doc(&st.db, auth.user.id, &id.to_string()).await?;
    if publish {
        save_revision(&st.db, &d, auth.user.id).await?;
    }
    Ok(d)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateReq {
    title: Option<String>,
    text: Option<String>,
    emoji: Option<String>,
    collection_id: Option<String>,
    parent_document_id: Option<String>,
    publish: Option<bool>,
    template: Option<bool>,
    template_id: Option<String>,
}

pub async fn create(State(st): State<AppState>, auth: Auth, Json(b): Json<CreateReq>) -> ApiResult<Json<Value>> {
    let d = create_doc(
        &st,
        &auth,
        NewDoc {
            title: b.title.unwrap_or_default(),
            text: b.text.unwrap_or_default(),
            emoji: b.emoji,
            collection_id: b.collection_id,
            parent_document_id: b.parent_document_id,
            publish: b.publish.unwrap_or(false),
            template: b.template.unwrap_or(false),
            template_id: b.template_id,
        },
    )
    .await?;
    crate::mentions::notify(&st, &auth.user, &d, None);
    if d.published_at.is_some() {
        crate::subscriptions::follow_automatically(&st, auth.user.id, &d).await;
        crate::subscriptions::notify(&st, &auth.user, &d, crate::subscriptions::Event::Published);
    }
    // drafts are private: only what is published is recorded
    if d.published_at.is_some() {
        let data = json!({ "new": true, "template": d.template, "collection": Target::collection_name(&st.db, d.collection_id).await });
        audit::record(&st, &auth, "documents.publish", Target::document(d.id, &d.title), data).await;
    }
    ok(d)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateReq {
    id: String,
    title: Option<String>,
    text: Option<String>,
    emoji: Option<String>,
    full_width: Option<bool>,
    publish: Option<bool>,
    collection_id: Option<String>,
    /// optimistic concurrency: the updatedAt the client last saw
    base_updated_at: Option<DateTime<Utc>>,
}

pub async fn update(State(st): State<AppState>, auth: Auth, Json(b): Json<UpdateReq>) -> ApiResult<Json<Value>> {
    let (d, _) = load_doc(&st.db, &auth, &b.id, Access::Write).await?;
    if let Some(base) = b.base_updated_at {
        if d.updated_by != auth.user.id && d.updated_at > base + Duration::milliseconds(1) {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "conflict",
                format!("{} changed this document while you were editing. Reload to see their changes.", d.updated_by_name),
            ));
        }
    }
    let mut collection_id = d.collection_id;
    let mut publishing = false;
    if b.publish == Some(true) && d.published_at.is_none() {
        if let Some(cid) = b.collection_id.as_deref().filter(|s| !s.is_empty()) {
            let (c, _) = load_collection(&st.db, &auth, cid, Access::Write).await?;
            if c.team_id != d.team_id {
                return Err(ApiError::bad_request("Collection belongs to another workspace"));
            }
            collection_id = Some(c.id);
        } else if let Some(cid) = collection_id {
            load_collection(&st.db, &auth, &cid.to_string(), Access::Write).await?;
        }
        if collection_id.is_none() && !d.template {
            return Err(ApiError::bad_request("Choose a collection to publish this document in"));
        }
        publishing = true;
    }
    sqlx::query(
        "UPDATE documents SET title = COALESCE($2, title), text = COALESCE($3, text), \
         emoji = CASE WHEN $4::text IS NULL THEN emoji WHEN $4 = '' THEN NULL ELSE $4 END, \
         full_width = COALESCE($5, full_width), collection_id = $6, \
         published_at = CASE WHEN $7 THEN now() ELSE published_at END, \
         position = CASE WHEN $7 THEN extract(epoch from now())::float8 ELSE position END, \
         updated_by = $8, updated_at = now() WHERE id = $1",
    )
    .bind(d.id)
    .bind(b.title.as_deref().map(|t| t.trim()))
    .bind(&b.text)
    .bind(&b.emoji)
    .bind(b.full_width)
    .bind(collection_id)
    .bind(publishing)
    .bind(auth.user.id)
    .execute(&st.db)
    .await?;
    let nd = find_doc(&st.db, auth.user.id, &d.id.to_string()).await?;
    let changed = nd.title != d.title || nd.text != d.text || nd.emoji != d.emoji;
    let mut new_session = false;
    if nd.published_at.is_some() && (changed || publishing) {
        new_session = save_revision(&st.db, &nd, auth.user.id).await?;
    }
    if nd.published_at.is_some() && (changed || publishing) {
        crate::subscriptions::follow_automatically(&st, auth.user.id, &nd).await;
    }
    if publishing {
        crate::subscriptions::notify(&st, &auth.user, &nd, crate::subscriptions::Event::Published);
    } else if new_session {
        crate::subscriptions::notify(&st, &auth.user, &nd, crate::subscriptions::Event::Updated);
        // a new editing session, as for the notifications: not every save
        let data = json!({ "collection": Target::collection_name(&st.db, nd.collection_id).await });
        crate::webhooks::dispatch(&st, &auth, nd.team_id, "documents.update", Target::document(nd.id, &nd.title), data);
    }
    if publishing {
        let data = json!({ "new": false, "template": nd.template, "collection": Target::collection_name(&st.db, nd.collection_id).await });
        audit::record(&st, &auth, "documents.publish", Target::document(nd.id, &nd.title), data).await;
    }
    crate::mentions::notify(&st, &auth.user, &nd, (!publishing).then_some(d.text.as_str()));
    ok(nd)
}

// ---------------------------------------------------------------------------
// structure
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveReq {
    id: String,
    collection_id: Option<String>,
    parent_document_id: Option<String>,
    index: Option<usize>,
}

pub async fn move_doc(State(st): State<AppState>, auth: Auth, Json(b): Json<MoveReq>) -> ApiResult<Json<Value>> {
    let (d, _) = load_doc(&st.db, &auth, &b.id, Access::Write).await?;
    if d.published_at.is_none() {
        return Err(ApiError::bad_request("Drafts cannot be moved, publish the document first"));
    }
    let tree = descendant_ids(&st.db, d.id).await?;
    let (target_collection, target_parent, target_team) =
        if let Some(p) = b.parent_document_id.as_deref().filter(|s| !s.is_empty()) {
            let (pd, _) = load_doc(&st.db, &auth, p, Access::Write).await?;
            if tree.contains(&pd.id) {
                return Err(ApiError::bad_request("Cannot move a document inside itself"));
            }
            let cid = pd
                .collection_id
                .ok_or_else(|| ApiError::bad_request("Target document is not in a collection"))?;
            (cid, Some(pd.id), pd.team_id)
        } else {
            let cid = b
                .collection_id
                .as_deref()
                .ok_or_else(|| ApiError::bad_request("collectionId or parentDocumentId is required"))?;
            let (c, _) = load_collection(&st.db, &auth, cid, Access::Write).await?;
            (c.id, None, c.team_id)
        };
    // to another workspace: the user must edit the document (checked above) and write the target
    // (load_collection / load_doc, which check the role in the target workspace)
    let other_workspace = target_team != d.team_id;
    if other_workspace && d.template {
        return Err(ApiError::bad_request("Templates cannot be moved to another workspace"));
    }
    let siblings: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM documents WHERE collection_id = $1 AND parent_document_id IS NOT DISTINCT FROM $2 AND id <> $3 \
         AND deleted_at IS NULL AND published_at IS NOT NULL AND template = false ORDER BY position, title",
    )
    .bind(target_collection)
    .bind(target_parent)
    .bind(d.id)
    .fetch_all(&st.db)
    .await?;
    let mut order: Vec<Uuid> = siblings.into_iter().map(|r| r.0).collect();
    let idx = b.index.unwrap_or(order.len()).min(order.len());
    order.insert(idx, d.id);

    let mut tx = st.db.begin().await?;
    sqlx::query("UPDATE documents SET collection_id = $2, parent_document_id = $3, updated_at = now() WHERE id = $1")
        .bind(d.id)
        .bind(target_collection)
        .bind(target_parent)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE documents SET collection_id = $2 WHERE id = ANY($1)")
        .bind(&tree)
        .bind(target_collection)
        .execute(&mut *tx)
        .await?;
    if other_workspace {
        // the whole subtree, its attachments and public links follow; links are revoked because the
        // target workspace may not allow public sharing
        let mut all = tree.clone();
        all.push(d.id);
        sqlx::query("UPDATE documents SET team_id = $2 WHERE id = ANY($1)").bind(&all).bind(target_team).execute(&mut *tx).await?;
        sqlx::query("UPDATE attachments SET team_id = $2 WHERE document_id = ANY($1)")
            .bind(&all)
            .bind(target_team)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE shares SET team_id = $2, revoked_at = COALESCE(revoked_at, now()) WHERE document_id = ANY($1)")
            .bind(&all)
            .bind(target_team)
            .execute(&mut *tx)
            .await?;
        tracing::info!(document = %d.id, documents = all.len(), from = %d.team_id, to = %target_team, "document moved to another workspace");
    }
    for (i, id) in order.iter().enumerate() {
        sqlx::query("UPDATE documents SET position = $2 WHERE id = $1")
            .bind(id)
            .bind(i as f64)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    if d.collection_id != Some(target_collection) || d.team_id != target_team {
        let data = json!({
            "from": Target::collection_name(&st.db, d.collection_id).await,
            "to": Target::collection_name(&st.db, Some(target_collection)).await,
            "nested": tree.len() - 1,
        });
        audit::record_in(&st, &auth, Some(d.team_id), "documents.move", Target::document(d.id, &d.title), data.clone()).await;
        if d.team_id != target_team {
            audit::record_in(&st, &auth, Some(target_team), "documents.move", Target::document(d.id, &d.title), data).await;
        }
    }
    ok(find_doc(&st.db, auth.user.id, &d.id.to_string()).await?)
}

#[derive(Deserialize)]
pub struct IdReq {
    id: String,
}

pub async fn duplicate(State(st): State<AppState>, auth: Auth, Json(b): Json<IdReq>) -> ApiResult<Json<Value>> {
    let (d, _) = load_doc(&st.db, &auth, &b.id, Access::Read).await?;
    let nd = create_doc(
        &st,
        &auth,
        NewDoc {
            title: format!("{} (copy)", d.title),
            text: d.text.clone(),
            emoji: d.emoji.clone(),
            collection_id: d.collection_id.map(|c| c.to_string()),
            parent_document_id: d.parent_document_id.map(|p| p.to_string()),
            publish: d.published_at.is_some(),
            template: d.template,
            template_id: None,
        },
    )
    .await?;
    ok(nd)
}

pub async fn archive(State(st): State<AppState>, auth: Auth, Json(b): Json<IdReq>) -> ApiResult<Json<Value>> {
    let (d, _) = load_doc(&st.db, &auth, &b.id, Access::Write).await?;
    if d.published_at.is_none() {
        return Err(ApiError::bad_request("Drafts cannot be archived"));
    }
    let ids = descendant_ids(&st.db, d.id).await?;
    sqlx::query("UPDATE documents SET archived_at = now() WHERE id = ANY($1) AND archived_at IS NULL")
        .bind(&ids)
        .execute(&st.db)
        .await?;
    audit::record(&st, &auth, "documents.archive", Target::document(d.id, &d.title), json!({ "nested": ids.len() - 1 })).await;
    ok(find_doc(&st.db, auth.user.id, &d.id.to_string()).await?)
}

pub async fn unpublish(State(st): State<AppState>, auth: Auth, Json(b): Json<IdReq>) -> ApiResult<Json<Value>> {
    let (d, _) = load_doc(&st.db, &auth, &b.id, Access::Write).await?;
    if d.created_by != auth.user.id && !auth.is_admin() {
        return Err(ApiError::forbidden("Only the author can unpublish a document"));
    }
    if !doc_children(&st.db, d.id).await?.is_empty() {
        return Err(ApiError::bad_request("Cannot unpublish a document with nested documents"));
    }
    sqlx::query("UPDATE documents SET published_at = NULL WHERE id = $1")
        .bind(d.id)
        .execute(&st.db)
        .await?;
    audit::record(&st, &auth, "documents.unpublish", Target::document(d.id, &d.title), json!({})).await;
    ok(find_doc(&st.db, auth.user.id, &d.id.to_string()).await?)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReq {
    id: String,
    revision_id: Option<Uuid>,
    collection_id: Option<String>,
}

pub async fn restore(State(st): State<AppState>, auth: Auth, Json(b): Json<RestoreReq>) -> ApiResult<Json<Value>> {
    let (d, _) = load_doc(&st.db, &auth, &b.id, Access::Write).await?;
    if let Some(rid) = b.revision_id {
        let rev: (String, String, Option<String>) =
            sqlx::query_as("SELECT title, text, emoji FROM revisions WHERE id = $1 AND document_id = $2")
                .bind(rid)
                .bind(d.id)
                .fetch_one(&st.db)
                .await?;
        sqlx::query("UPDATE documents SET title = $2, text = $3, emoji = $4, updated_by = $5, updated_at = now() WHERE id = $1")
            .bind(d.id)
            .bind(&rev.0)
            .bind(&rev.1)
            .bind(&rev.2)
            .bind(auth.user.id)
            .execute(&st.db)
            .await?;
        let nd = find_doc(&st.db, auth.user.id, &d.id.to_string()).await?;
        if save_revision(&st.db, &nd, auth.user.id).await? {
            crate::subscriptions::notify(&st, &auth.user, &nd, crate::subscriptions::Event::Updated);
        }
        if nd.published_at.is_some() {
            audit::record(&st, &auth, "documents.restore", Target::document(nd.id, &nd.title), json!({ "from": "revision" })).await;
        }
        return ok(nd);
    }

    let ids = descendant_ids(&st.db, d.id).await?;
    if d.deleted_at.is_some() {
        let mut cid = d.collection_id;
        let alive: Option<(Uuid,)> = match cid {
            Some(c) => sqlx::query_as("SELECT id FROM collections WHERE id = $1 AND deleted_at IS NULL")
                .bind(c)
                .fetch_optional(&st.db)
                .await?,
            None => None,
        };
        if alive.is_none() && d.published_at.is_some() {
            let target = b
                .collection_id
                .as_deref()
                .ok_or_else(|| ApiError::bad_request("The original collection was deleted, choose another collection"))?;
            let (c, _) = load_collection(&st.db, &auth, target, Access::Write).await?;
            cid = Some(c.id);
        } else if alive.is_some() {
            load_collection(&st.db, &auth, &cid.unwrap().to_string(), Access::Write).await?;
        }
        let parent_ok: Option<(Uuid,)> = match d.parent_document_id {
            Some(p) => sqlx::query_as(
                "SELECT id FROM documents WHERE id = $1 AND deleted_at IS NULL AND collection_id IS NOT DISTINCT FROM $2",
            )
            .bind(p)
            .bind(cid)
            .fetch_optional(&st.db)
            .await?,
            None => None,
        };
        let mut tx = st.db.begin().await?;
        sqlx::query("UPDATE documents SET deleted_at = NULL, collection_id = $2 WHERE id = ANY($1)")
            .bind(&ids)
            .bind(cid)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE documents SET parent_document_id = $2 WHERE id = $1")
            .bind(d.id)
            .bind(parent_ok.map(|p| p.0))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    } else if d.archived_at.is_some() {
        let parent_archived: Option<(Uuid,)> = match d.parent_document_id {
            Some(p) => sqlx::query_as("SELECT id FROM documents WHERE id = $1 AND archived_at IS NOT NULL")
                .bind(p)
                .fetch_optional(&st.db)
                .await?,
            None => None,
        };
        let mut tx = st.db.begin().await?;
        sqlx::query("UPDATE documents SET archived_at = NULL WHERE id = ANY($1)")
            .bind(&ids)
            .execute(&mut *tx)
            .await?;
        if parent_archived.is_some() {
            sqlx::query("UPDATE documents SET parent_document_id = NULL WHERE id = $1")
                .bind(d.id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
    }
    if d.published_at.is_some() && (d.deleted_at.is_some() || d.archived_at.is_some()) {
        let from = if d.deleted_at.is_some() { "trash" } else { "archive" };
        audit::record(&st, &auth, "documents.restore", Target::document(d.id, &d.title), json!({ "from": from, "nested": ids.len() - 1 })).await;
    }
    ok(find_doc(&st.db, auth.user.id, &d.id.to_string()).await?)
}

#[derive(Deserialize)]
pub struct DeleteReq {
    id: String,
    permanent: Option<bool>,
}

pub async fn delete(State(st): State<AppState>, auth: Auth, Json(b): Json<DeleteReq>) -> ApiResult<Json<Value>> {
    let (d, _) = load_doc(&st.db, &auth, &b.id, Access::Write).await?;
    let ids = descendant_ids(&st.db, d.id).await?;
    if b.permanent == Some(true) {
        if d.deleted_at.is_none() {
            return Err(ApiError::bad_request("Move the document to the trash first"));
        }
        sqlx::query("DELETE FROM documents WHERE id = ANY($1)").bind(&ids).execute(&st.db).await?;
    } else {
        sqlx::query("UPDATE documents SET deleted_at = now() WHERE id = ANY($1) AND deleted_at IS NULL")
            .bind(&ids)
            .execute(&st.db)
            .await?;
    }
    if d.published_at.is_some() {
        let data = json!({ "permanent": b.permanent == Some(true), "nested": ids.len() - 1 });
        audit::record(&st, &auth, "documents.delete", Target::document(d.id, &d.title), data).await;
    }
    ok(json!({ "success": true }))
}

// ---------------------------------------------------------------------------
// search / import / export
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchReq {
    query: String,
    collection_id: Option<Uuid>,
    /// Search every workspace the user belongs to (session only: API keys stay in their workspace)
    #[serde(default)]
    all_workspaces: bool,
    /// Also search archived documents (they are left out by default)
    #[serde(default)]
    include_archived: bool,
    limit: Option<i64>,
    offset: Option<i64>,
}

#[derive(FromRow)]
struct SearchRow {
    #[sqlx(flatten)]
    document: DocRow,
    context: String,
    ranking: f32,
    collection_name: Option<String>,
}

fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

pub async fn search(State(st): State<AppState>, auth: Auth, Json(b): Json<SearchReq>) -> ApiResult<Json<Value>> {
    let q = b.query.trim();
    if q.is_empty() {
        return ok(Vec::<Value>::new());
    }
    // API keys search the workspaces they are valid in
    let (teams, ids) = if b.all_workspaces {
        readable_collection_ids_all_teams(&st.db, &auth).await?
    } else {
        (vec![auth.team()?], readable_collection_ids(&st.db, &auth).await?)
    };
    let (limit, offset) = page(b.limit, b.offset);
    let access = access_sql(&auth, true);
    let sql = format!(
        "SELECT {DOC_COLUMNS}, \
           ts_headline('simple', d.text, q, 'StartSel=⟪, StopSel=⟫, MaxFragments=2, MinWords=8, MaxWords=24, FragmentDelimiter=\" … \"') AS context, \
           (ts_rank(d.search_vector, q) + CASE WHEN d.title ILIKE $6 THEN 1.0 ELSE 0.0 END)::real AS ranking, \
           (SELECT c.name FROM collections c WHERE c.id = d.collection_id) AS collection_name \
         {DOC_FROM} CROSS JOIN websearch_to_tsquery('simple', $4) AS q \
         WHERE {access} AND ($9 OR d.archived_at IS NULL) AND d.template = false AND ($5::uuid IS NULL OR d.collection_id = $5) \
           AND (d.search_vector @@ q OR d.title ILIKE $6 OR d.text ILIKE $6) \
         ORDER BY ranking DESC, d.updated_at DESC LIMIT $7 OFFSET $8"
    );
    let rows: Vec<SearchRow> = sqlx::query_as(&sql)
        .bind(auth.user.id)
        .bind(&teams)
        .bind(&ids)
        .bind(q)
        .bind(b.collection_id)
        .bind(format!("%{}%", escape_like(q)))
        .bind(limit)
        .bind(offset)
        .bind(b.include_archived)
        .fetch_all(&st.db)
        .await?;
    let out: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            json!({ "context": r.context, "ranking": r.ranking, "document": r.document, "collectionName": r.collection_name })
        })
        .collect();
    ok(out)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedSearchReq {
    share_id: String,
    query: String,
}

#[derive(FromRow)]
struct SharedHit {
    id: Uuid,
    url_id: String,
    title: String,
    emoji: Option<String>,
    context: String,
}

/// shares.search - searches the documents a public link opens, for its readers: only titles and
/// snippets of those documents, never of the rest of the workspace
pub async fn search_shared(State(st): State<AppState>, auth: Option<Auth>, Json(b): Json<SharedSearchReq>) -> ApiResult<Json<Value>> {
    let share = crate::api::shares::public_share(&st, &b.share_id)
        .await?
        .ok_or_else(|| ApiError::not_found("This link is no longer valid"))?;
    crate::api::shares::check_audience(&st, auth.as_ref(), &share).await?;
    let q = b.query.trim();
    if q.is_empty() {
        return ok(Vec::<Value>::new());
    }
    let ids = crate::api::shares::link_documents(&st, &share).await?;
    let rows: Vec<SharedHit> = sqlx::query_as(
        "SELECT d.id, d.url_id, d.title, d.emoji, \
           ts_headline('simple', d.text, q, 'StartSel=⟪, StopSel=⟫, MaxFragments=2, MinWords=8, MaxWords=24, FragmentDelimiter=\" … \"') AS context \
         FROM documents d CROSS JOIN websearch_to_tsquery('simple', $2) AS q \
         WHERE d.id = ANY($1) AND (d.search_vector @@ q OR d.title ILIKE $3 OR d.text ILIKE $3) \
         ORDER BY (ts_rank(d.search_vector, q) + CASE WHEN d.title ILIKE $3 THEN 1.0 ELSE 0.0 END) DESC, d.updated_at DESC \
         LIMIT 25",
    )
    .bind(&ids)
    .bind(q)
    .bind(format!("%{}%", escape_like(q)))
    .fetch_all(&st.db)
    .await?;
    let out: Vec<Value> = rows
        .into_iter()
        .map(|r| json!({ "id": r.id, "urlId": r.url_id, "title": r.title, "emoji": r.emoji, "context": r.context }))
        .collect();
    ok(out)
}

pub async fn export(State(st): State<AppState>, auth: Auth, Json(b): Json<IdReq>) -> ApiResult<Json<Value>> {
    if !st.settings().allow_markdown_export {
        return Err(ApiError::forbidden("Downloading documents has been disabled by the administrator"));
    }
    let (d, _) = load_doc(&st.db, &auth, &b.id, Access::Read).await?;
    let title = match &d.emoji {
        Some(e) => format!("{e} {}", d.title),
        None => d.title.clone(),
    };
    if d.published_at.is_some() {
        audit::record(&st, &auth, "documents.export", Target::document(d.id, &d.title), json!({ "format": "markdown" })).await;
    }
    ok(format!("# {title}\n\n{}", crate::html_md::html_tables_to_gfm(&d.text)))
}

pub async fn import(State(st): State<AppState>, auth: Auth, mut mp: Multipart) -> ApiResult<Json<Value>> {
    let mut file: Option<(String, String)> = None;
    let mut collection_id = None;
    let mut parent_id = None;
    let mut publish = true;
    while let Some(field) = mp.next_field().await.map_err(|e| ApiError::bad_request(e.to_string()))? {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "file" => {
                let fname = field.file_name().unwrap_or("Untitled.md").to_string();
                let bytes = field.bytes().await.map_err(|e| ApiError::bad_request(e.to_string()))?;
                let text = String::from_utf8(bytes.to_vec())
                    .map_err(|_| ApiError::bad_request("Only UTF-8 Markdown or text files can be imported"))?;
                file = Some((fname, text));
            }
            "collectionId" => collection_id = Some(field.text().await.unwrap_or_default()),
            "parentDocumentId" => parent_id = Some(field.text().await.unwrap_or_default()),
            "publish" => publish = field.text().await.unwrap_or_default() != "false",
            _ => {}
        }
    }
    let (fname, mut text) = file.ok_or_else(|| ApiError::bad_request("file is required"))?;
    let mut title = fname
        .rsplit_once('.')
        .map(|(a, _)| a.to_string())
        .unwrap_or(fname.clone());
    let trimmed = text.trim_start().to_string();
    if let Some(rest) = trimmed.strip_prefix("# ") {
        let (first, remaining) = rest.split_once('\n').unwrap_or((rest, ""));
        title = first.trim().to_string();
        text = remaining.trim_start_matches('\n').to_string();
    }
    let d = create_doc(
        &st,
        &auth,
        NewDoc {
            title,
            text,
            emoji: None,
            collection_id,
            parent_document_id: parent_id,
            publish,
            template: false,
            template_id: None,
        },
    )
    .await?;
    if d.published_at.is_some() {
        audit::record(&st, &auth, "data.import", Target::document(d.id, &d.title), json!({ "format": "file", "documents": 1 })).await;
    }
    ok(d)
}

#[cfg(test)]
mod tests {
    use super::replace_template_variables;

    #[test]
    fn template_variables() {
        let now = chrono::NaiveDate::from_ymd_opt(2026, 10, 7).unwrap().and_hms_opt(15, 5, 0).unwrap();
        let text = "{date} | {time} | {datetime} | {author} | {other}";
        assert_eq!(
            replace_template_variables(text, "Ada", Some("en"), now),
            "October 7, 2026 | 3:05 PM | October 7, 2026 at 3:05 PM | Ada | {other}"
        );
        assert_eq!(
            replace_template_variables(text, "Ada", Some("it"), now),
            "7 ottobre 2026 | 15:05 | 7 ottobre 2026 alle ore 15:05 | Ada | {other}"
        );
        assert_eq!(replace_template_variables("{author} {author}", "$1", None, now), "$1 $1");
    }
}
