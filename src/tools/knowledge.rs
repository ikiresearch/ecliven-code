//! Agent tools backed by the project knowledge engine.

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::knowledge::{embed, KnowledgeStore, PlanStep};
use crate::tools::{Tool, ToolContext, ToolError, ToolOutput, ToolRisk};

async fn with_store<T: Send + 'static>(
    ctx: &ToolContext,
    refresh: bool,
    f: impl FnOnce(&mut KnowledgeStore) -> Result<T, String> + Send + 'static,
) -> Result<T, ToolError> {
    let ws = ctx.workspace_root.clone();
    tokio::task::spawn_blocking(move || {
        let mut store = KnowledgeStore::open(&ws)?;
        if refresh {
            store.refresh()?;
        }
        f(&mut store)
    })
    .await
    .map_err(|e| ToolError::Execution(e.to_string()))?
    .map_err(ToolError::Execution)
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn limit_arg(args: &Value, ctx: &ToolContext, normal: usize) -> usize {
    let default = if ctx.knowledge.saver { normal / 2 } else { normal };
    args.get("limit")
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .unwrap_or(default)
        .clamp(1, 50)
}

pub struct CodeSearchTool;

#[async_trait]
impl Tool for CodeSearchTool {
    fn name(&self) -> &str {
        "code_search"
    }

    fn description(&self) -> &str {
        "Search the project index (full text, plus semantic when embeddings are configured). Returns path:line ranges and short snippets; much cheaper than reading files. The index refreshes changed files first, but read a file before editing it."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "query": { "type": "string", "description": "Words, identifiers or a natural-language question" },
                "limit": { "type": "integer", "description": "Maximum results (default 10)" },
                "mode": { "type": "string", "enum": ["auto", "text", "semantic"], "description": "auto = text, plus semantic if available" }
            },
            "required": ["query"]
        })
    }

    fn risk_level(&self) -> ToolRisk {
        ToolRisk::ReadOnly
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput, ToolError> {
        let query = str_arg(args, "query")
            .ok_or_else(|| ToolError::InvalidArgs("Missing required string 'query'".into()))?
            .to_string();
        let limit = limit_arg(args, ctx, 10);
        let mode = str_arg(args, "mode").unwrap_or("auto").to_string();
        let snippet = if ctx.knowledge.saver { 8 } else { 16 };
        let q = query.clone();
        let mut hits = if mode == "semantic" {
            with_store(ctx, true, |_| Ok(Vec::new())).await?
        } else {
            with_store(ctx, true, move |s| s.search_text(&q, limit, snippet)).await?
        };

        let mut note = String::new();
        let semantic_allowed = mode == "semantic" || (mode == "auto" && !ctx.knowledge.saver);
        match (&ctx.knowledge.embedding, semantic_allowed) {
            (Some(client), true) => match embed::semantic_search(client, &ctx.workspace_root, &query, limit).await {
                Ok(sem) => {
                    for h in sem {
                        if !hits.iter().any(|x| x.path == h.path && x.start_line == h.start_line) {
                            hits.push(h);
                        }
                    }
                }
                Err(e) => note = format!("\n(semantic search unavailable: {e})"),
            },
            (None, true) if mode == "semantic" => {
                note = "\n(semantic search is off: set [knowledge] embeddings = \"provider/model\")".into()
            }
            _ => {}
        }
        hits.truncate(limit);
        if hits.is_empty() {
            return Ok(ToolOutput::ok(format!("No indexed matches for '{query}'.{note}")));
        }
        let lines: Vec<String> = hits
            .iter()
            .map(|h| {
                if h.snippet.is_empty() {
                    format!("{}:{}-{} (semantic)", h.path, h.start_line, h.end_line)
                } else {
                    format!("{}:{}-{}  {}", h.path, h.start_line, h.end_line, h.snippet)
                }
            })
            .collect();
        Ok(ToolOutput::ok(format!("{}{note}", lines.join("\n"))))
    }
}

pub struct FindSymbolTool;

#[async_trait]
impl Tool for FindSymbolTool {
    fn name(&self) -> &str {
        "find_symbol"
    }

    fn description(&self) -> &str {
        "Find where a function, type, class or module is defined (exact or prefix match), plus files that import it and places that mention it. Pass 'path' instead to outline the symbols of one file."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Symbol name or prefix" },
                "path": { "type": "string", "description": "Workspace-relative file to outline" },
                "references": { "type": "boolean", "description": "Also list importers and mentions (default true)" }
            }
        })
    }

    fn risk_level(&self) -> ToolRisk {
        ToolRisk::ReadOnly
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput, ToolError> {
        let limit = limit_arg(args, ctx, 20);
        if let Some(path) = str_arg(args, "path") {
            let rel = path.trim_start_matches("./").replace('\\', "/");
            let syms = with_store(ctx, true, move |s| s.symbols_in(&rel, limit * 5)).await?;
            if syms.is_empty() {
                return Ok(ToolOutput::ok(format!("No indexed symbols in {path}.")));
            }
            let out: Vec<String> = syms.iter().map(|s| format!("{}  {}", s.render(), s.signature)).collect();
            return Ok(ToolOutput::ok(out.join("\n")));
        }
        let name = str_arg(args, "name")
            .ok_or_else(|| ToolError::InvalidArgs("Pass 'name' or 'path'".into()))?
            .to_string();
        let refs = args.get("references").and_then(Value::as_bool).unwrap_or(true);
        let saver = ctx.knowledge.saver;
        let report = with_store(ctx, true, move |s| {
            let mut out = Vec::new();
            let defs = s.find_symbols(&name, limit)?;
            if defs.is_empty() {
                out.push(format!("No definition named '{name}' in the index."));
            }
            for d in &defs {
                out.push(format!("def {}  {}", d.render(), d.signature));
            }
            if refs {
                for (path, target) in s.importers(&name, limit)? {
                    out.push(format!("import {path} ({target})"));
                }
                for h in s.search_text(&name, limit, if saver { 6 } else { 10 })? {
                    if !defs.iter().any(|d| d.path == h.path && d.line >= h.start_line && d.line <= h.end_line) {
                        out.push(format!("mention {}:{}-{}  {}", h.path, h.start_line, h.end_line, h.snippet));
                    }
                }
            }
            Ok(out.join("\n"))
        })
        .await?;
        Ok(ToolOutput::ok(report))
    }
}

pub struct MemorySearchTool;

#[async_trait]
impl Tool for MemorySearchTool {
    fn name(&self) -> &str {
        "memory_search"
    }

    fn description(&self) -> &str {
        "Search saved project and user memories (conventions, decisions, gotchas, preferences). Results show provenance; entries marked POSSIBLY STALE cite files that changed and must be re-verified."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "query": { "type": "string", "description": "Topic to recall; empty lists recent memories" },
                "limit": { "type": "integer" }
            }
        })
    }

    fn risk_level(&self) -> ToolRisk {
        ToolRisk::ReadOnly
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput, ToolError> {
        let query = str_arg(args, "query").unwrap_or("").to_string();
        let limit = limit_arg(args, ctx, 10);
        let q = query.clone();
        let mut found = with_store(ctx, true, move |s| s.search_memories(&q, limit)).await?;
        let user = tokio::task::spawn_blocking(move || {
            KnowledgeStore::open_user().and_then(|u| u.search_memories(&query, limit))
        })
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
        found.extend(user);
        if found.is_empty() {
            return Ok(ToolOutput::ok("No matching memories."));
        }
        Ok(ToolOutput::ok(found.iter().map(|m| m.render()).collect::<Vec<_>>().join("\n")))
    }
}

pub struct MemorySaveTool;

#[async_trait]
impl Tool for MemorySaveTool {
    fn name(&self) -> &str {
        "memory_save"
    }

    fn description(&self) -> &str {
        "Save one durable, verified fact for future sessions (not task progress). Cite the files it depends on in 'sources' so it is flagged when they change. scope=user for personal preferences shared across projects."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "text": { "type": "string", "description": "One concise sentence" },
                "kind": { "type": "string", "enum": crate::knowledge::memory::MEMORY_KINDS },
                "scope": { "type": "string", "enum": ["project", "user"] },
                "sources": { "type": "array", "items": { "type": "string" }, "description": "Workspace-relative paths" }
            },
            "required": ["text"]
        })
    }

    fn risk_level(&self) -> ToolRisk {
        ToolRisk::ReadOnly
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput, ToolError> {
        let text = str_arg(args, "text")
            .ok_or_else(|| ToolError::InvalidArgs("Missing required string 'text'".into()))?
            .to_string();
        let kind = str_arg(args, "kind").unwrap_or("fact").to_string();
        let scope = if str_arg(args, "scope") == Some("user") { "user" } else { "project" };
        let sources: Vec<String> = args
            .get("sources")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
            .unwrap_or_default();
        let id = if scope == "user" {
            tokio::task::spawn_blocking(move || KnowledgeStore::open_user()?.add_memory("user", &kind, &text, &[]))
                .await
                .map_err(|e| ToolError::Execution(e.to_string()))?
                .map_err(ToolError::Execution)?
        } else {
            with_store(ctx, true, move |s| s.add_memory("project", &kind, &text, &sources)).await?
        };
        let prefix = if scope == "user" { "u" } else { "m" };
        Ok(ToolOutput::ok(format!("Saved memory {prefix}{id}.")))
    }
}

pub struct UpdatePlanTool;

#[async_trait]
impl Tool for UpdatePlanTool {
    fn name(&self) -> &str {
        "update_plan"
    }

    fn description(&self) -> &str {
        "Record the goal and step plan of the current multi-step task (persisted across sessions). Send the full step list each time; set status=done when the task is finished."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "goal": { "type": "string", "description": "Task goal; starts a new task if it differs from the active one" },
                "steps": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "step": { "type": "string" },
                            "status": { "type": "string", "enum": ["pending", "in_progress", "done"] }
                        },
                        "required": ["step"]
                    }
                },
                "status": { "type": "string", "enum": ["active", "done", "abandoned"] }
            }
        })
    }

    fn risk_level(&self) -> ToolRisk {
        ToolRisk::ReadOnly
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput, ToolError> {
        let goal = str_arg(args, "goal").map(String::from);
        let status = str_arg(args, "status").map(String::from);
        let steps: Vec<PlanStep> = match args.get("steps") {
            Some(v) => serde_json::from_value(v.clone())
                .map_err(|e| ToolError::InvalidArgs(format!("Invalid steps: {e}")))?,
            None => Vec::new(),
        };
        let task = with_store(ctx, false, move |s| s.update_plan(goal.as_deref(), &steps, status.as_deref())).await?;
        Ok(ToolOutput::ok(format!(
            "Task #{} ({}): {}\n{}",
            task.id,
            task.status,
            task.goal,
            task.render_plan()
        )))
    }
}

fn name_arg(args: &Value) -> Result<String, ToolError> {
    str_arg(args, "name")
        .map(str::to_string)
        .ok_or_else(|| ToolError::InvalidArgs("missing 'name'".into()))
}

pub struct ReadSymbolTool;

#[async_trait]
impl Tool for ReadSymbolTool {
    fn name(&self) -> &str {
        "read_symbol"
    }

    fn description(&self) -> &str {
        "Read only the source of one function, method, type or class (by name, optionally `Type::method` or with 'path'), instead of the whole file. Cheaper than read_file for large files."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Symbol name, or Parent::name" },
                "path": { "type": "string", "description": "Workspace-relative file to disambiguate" }
            },
            "required": ["name"]
        })
    }

    fn risk_level(&self) -> ToolRisk {
        ToolRisk::ReadOnly
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput, ToolError> {
        let name = name_arg(args)?;
        let path = str_arg(args, "path").map(|p| p.trim_start_matches("./").replace('\\', "/"));
        let root = ctx.workspace_root.clone();
        let report = with_store(ctx, true, move |s| {
            let defs = s.definitions(&name, path.as_deref(), 3)?;
            if defs.is_empty() {
                return Ok(format!("No definition named '{name}'. Try find_symbol for prefix matches."));
            }
            let mut out = Vec::new();
            for d in defs {
                let text = std::fs::read_to_string(root.join(&d.path)).map_err(|e| e.to_string())?;
                let end = if d.end_line > d.line { d.end_line } else { d.line + 40 };
                let body: Vec<String> = text
                    .lines()
                    .enumerate()
                    .skip(d.line.saturating_sub(1) as usize)
                    .take((end - d.line + 1).min(400) as usize)
                    .map(|(i, l)| format!("{:>5} {l}", i + 1))
                    .collect();
                out.push(format!("{}\n{}", d.render(), body.join("\n")));
            }
            Ok(out.join("\n\n"))
        })
        .await?;
        Ok(ToolOutput::ok(report))
    }
}

pub struct FindReferencesTool;

#[async_trait]
impl Tool for FindReferencesTool {
    fn name(&self) -> &str {
        "find_references"
    }

    fn description(&self) -> &str {
        "List where a function is called or a type is used, with the enclosing function of each site (parsed for Rust, Python, JS/TS and Go; text matches elsewhere)."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Function, method or type name" },
                "kind": { "type": "string", "enum": ["call", "type"], "description": "Only calls or only type uses" },
                "limit": { "type": "integer" }
            },
            "required": ["name"]
        })
    }

    fn risk_level(&self) -> ToolRisk {
        ToolRisk::ReadOnly
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput, ToolError> {
        let name = name_arg(args)?;
        let short = name.rsplit([':', '.']).next().unwrap_or(&name).to_string();
        let kind = str_arg(args, "kind").map(str::to_string);
        let limit = limit_arg(args, ctx, 30);
        let report = with_store(ctx, true, move |s| {
            let refs = s.references(&short, kind.as_deref(), limit)?;
            if refs.is_empty() {
                let hits = s.search_text(&short, limit.min(10), 8)?;
                if hits.is_empty() {
                    return Ok(format!("No references to '{short}'."));
                }
                let lines: Vec<String> = hits.iter().map(|h| format!("text {}:{}-{}  {}", h.path, h.start_line, h.end_line, h.snippet)).collect();
                return Ok(format!("No parsed references; text matches:\n{}", lines.join("\n")));
            }
            let lines: Vec<String> = refs
                .iter()
                .map(|r| {
                    let inside = if r.caller.is_empty() { String::new() } else { format!(" in {}", r.caller) };
                    format!("{} {}:{}{inside}", r.kind, r.path, r.line)
                })
                .collect();
            Ok(format!("{} reference(s) to '{short}':\n{}", refs.len(), lines.join("\n")))
        })
        .await?;
        Ok(ToolOutput::ok(report))
    }
}

pub struct CallGraphTool;

#[async_trait]
impl Tool for CallGraphTool {
    fn name(&self) -> &str {
        "call_graph"
    }

    fn description(&self) -> &str {
        "Show who calls a function (callers) and what it calls (callees), up to 3 levels. Names are matched by identifier, so same-named functions in different files are merged."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Function or method name" },
                "direction": { "type": "string", "enum": ["callers", "callees", "both"] },
                "depth": { "type": "integer", "description": "1-3, default 1" }
            },
            "required": ["name"]
        })
    }

    fn risk_level(&self) -> ToolRisk {
        ToolRisk::ReadOnly
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput, ToolError> {
        let name = name_arg(args)?;
        let name = name.rsplit([':', '.']).next().unwrap_or(&name).to_string();
        let direction = str_arg(args, "direction").unwrap_or("both").to_string();
        let depth = args.get("depth").and_then(Value::as_u64).unwrap_or(1).clamp(1, 3) as usize;
        let per_level = if ctx.knowledge.saver { 8 } else { 15 };
        let report = with_store(ctx, true, move |s| {
            let mut out = Vec::new();
            if direction != "callees" {
                out.push(format!("Callers of {name}:"));
                let mut frontier = vec![name.clone()];
                let mut seen = std::collections::HashSet::from([name.clone()]);
                for level in 1..=depth {
                    let mut next = Vec::new();
                    for f in &frontier {
                        for r in s.references(f, Some("call"), per_level)? {
                            let who = if r.caller.is_empty() { "<top level>".to_string() } else { r.caller.clone() };
                            out.push(format!("{}{} ({}:{}) -> {f}", "  ".repeat(level), who, r.path, r.line));
                            if !r.caller.is_empty() && seen.insert(r.caller.clone()) {
                                next.push(r.caller);
                            }
                        }
                    }
                    frontier = next;
                }
            }
            if direction != "callers" {
                out.push(format!("Callees of {name}:"));
                let mut frontier = vec![name.clone()];
                let mut seen = std::collections::HashSet::from([name.clone()]);
                for level in 1..=depth {
                    let mut next = Vec::new();
                    for f in &frontier {
                        for (callee, path, line) in s.callees(f, per_level)? {
                            let defined = s
                                .definitions(&callee, None, 1)?
                                .first()
                                .map(|d| format!(" [def {}:{}]", d.path, d.line))
                                .unwrap_or_default();
                            out.push(format!("{}{f} -> {callee} ({path}:{line}){defined}", "  ".repeat(level)));
                            if seen.insert(callee.clone()) {
                                next.push(callee);
                            }
                        }
                    }
                    frontier = next;
                }
            }
            Ok(out.join("\n"))
        })
        .await?;
        Ok(ToolOutput::ok(report))
    }
}

pub struct ImpactTool;

#[async_trait]
impl Tool for ImpactTool {
    fn name(&self) -> &str {
        "impact"
    }

    fn description(&self) -> &str {
        "Before changing a file or symbol, list the files that depend on it (via resolved imports and references) and the tests most likely affected."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "Workspace-relative file" },
                "name": { "type": "string", "description": "Symbol name (alternative to path)" },
                "depth": { "type": "integer", "description": "Import levels to follow, 1-4, default 2" }
            }
        })
    }

    fn risk_level(&self) -> ToolRisk {
        ToolRisk::ReadOnly
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput, ToolError> {
        let path = str_arg(args, "path").map(|p| p.trim_start_matches("./").replace('\\', "/"));
        let name = str_arg(args, "name").map(str::to_string);
        if path.is_none() && name.is_none() {
            return Err(ToolError::InvalidArgs("Pass 'path' or 'name'".into()));
        }
        let depth = args.get("depth").and_then(Value::as_u64).unwrap_or(2).clamp(1, 4) as usize;
        let limit = limit_arg(args, ctx, 40);
        let report = with_store(ctx, true, move |s| {
            let mut targets: Vec<String> = path.into_iter().collect();
            let mut users: Vec<String> = Vec::new();
            if let Some(n) = &name {
                for d in s.definitions(n, None, 5)? {
                    if !targets.contains(&d.path) {
                        targets.push(d.path);
                    }
                }
                let short = n.rsplit([':', '.']).next().unwrap_or(n);
                for r in s.references(short, None, 200)? {
                    if !targets.contains(&r.path) && !users.contains(&r.path) {
                        users.push(r.path);
                    }
                }
            }
            if targets.is_empty() {
                return Ok("Nothing in the index matches; check the path or name.".to_string());
            }
            let mut out = vec![format!("Target: {}", targets.join(", "))];
            let deps: Vec<String> = targets.iter().flat_map(|t| s.dependencies(t).unwrap_or_default()).collect();
            if !deps.is_empty() {
                out.push(format!("Depends on: {}", deps.join(", ")));
            }
            let mut dependents = s.dependents(&targets, depth, limit)?;
            for u in users {
                if !dependents.iter().any(|(p, _)| *p == u) {
                    dependents.push((u, 1));
                }
            }
            if dependents.is_empty() {
                out.push("No dependents found in the index.".into());
            } else {
                let (tests, code): (Vec<_>, Vec<_>) =
                    dependents.iter().partition(|(p, _)| crate::knowledge::graph::is_test_path(p));
                if !code.is_empty() {
                    out.push(format!("Dependents ({}):", code.len()));
                    out.extend(code.iter().map(|(p, d)| format!("  {p} (distance {d})")));
                }
                if !tests.is_empty() {
                    out.push(format!("Tests likely affected ({}):", tests.len()));
                    out.extend(tests.iter().map(|(p, _)| format!("  {p}")));
                }
            }
            Ok(out.join("\n"))
        })
        .await?;
        Ok(ToolOutput::ok(report))
    }
}

pub struct LoadSkillTool;

#[async_trait]
impl Tool for LoadSkillTool {
    fn name(&self) -> &str {
        "load_skill"
    }

    fn description(&self) -> &str {
        "Load the full instructions of a skill listed in the system prompt. Call it before working on a task that matches the skill's description."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": { "name": { "type": "string", "description": "Skill name from the list" } },
            "required": ["name"]
        })
    }

    fn risk_level(&self) -> ToolRisk {
        ToolRisk::ReadOnly
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput, ToolError> {
        let name = str_arg(args, "name")
            .ok_or_else(|| ToolError::InvalidArgs("missing 'name'".into()))?
            .to_string();
        let root = ctx.workspace_root.clone();
        let found = tokio::task::spawn_blocking(move || crate::agent::skills::load_body(&root, &name))
            .await
            .map_err(|e| ToolError::Execution(e.to_string()))?;
        match found {
            Some((skill, body)) => Ok(ToolOutput::ok(format!(
                "Skill '{}' ({}):\n\n{}",
                skill.name,
                skill.path.display(),
                body
            ))),
            None => Err(ToolError::InvalidArgs("unknown skill; see the skills list in the system prompt".into())),
        }
    }
}
