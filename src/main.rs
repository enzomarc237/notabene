use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use directories::ProjectDirs;
use eframe::egui::{self, ComboBox, Context, ProgressBar, ScrollArea, TextEdit};
use printpdf::{BuiltinFont, Mm, PdfDocument};
use pulldown_cmark::{Parser, html};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

fn main() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1450.0, 900.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Notabene",
        options,
        Box::new(|_cc| Ok(Box::new(NotabeneApp::new()))),
    )
}

#[derive(Debug, Error)]
enum AppError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("PDF export error: {0}")]
    Pdf(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct AppData {
    projects: Vec<Project>,
    ungrouped_documents: Vec<Document>,
    ungrouped_tasks: Vec<Task>,
    ungrouped_chat: Vec<ChatMessage>,
    activity_log: Vec<ActivityEntry>,
    sync: SyncState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Project {
    id: Uuid,
    name: String,
    documents: Vec<Document>,
    tasks: Vec<Task>,
    chat_history: Vec<ChatMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Document {
    id: Uuid,
    title: String,
    kind: DocumentKind,
    markdown: String,
    updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
enum DocumentKind {
    Prd,
    TechnicalArchitecture,
    DesignSpecification,
    DetailedSpec,
    TaskBreakdown,
    ImplementationPlan,
    Note,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Task {
    id: Uuid,
    title: String,
    status: TaskStatus,
    created_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
enum TaskStatus {
    Todo,
    InProgress,
    Done,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ChatMessage {
    role: ChatRole,
    content: String,
    timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
enum ChatRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ActivityEntry {
    id: Uuid,
    timestamp: DateTime<Utc>,
    detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct SyncState {
    last_synced_at: Option<DateTime<Utc>>,
    pending_changes: u64,
}

#[derive(Debug, Clone, Copy)]
enum ExportFormat {
    Markdown,
    Html,
    Pdf,
}

struct Storage {
    path: PathBuf,
}

impl Storage {
    fn default_path() -> PathBuf {
        ProjectDirs::from("com", "enzomarc237", "notabene")
            .map(|dirs| dirs.data_local_dir().join("notabene-data.json"))
            .unwrap_or_else(|| PathBuf::from("notabene-data.json"))
    }

    fn new() -> Self {
        Self {
            path: Self::default_path(),
        }
    }

    fn with_path(path: PathBuf) -> Self {
        Self { path }
    }

    fn load(&self) -> Result<AppData, AppError> {
        if !self.path.exists() {
            return Ok(AppData::default());
        }

        let raw = fs::read_to_string(&self.path)?;
        Ok(serde_json::from_str::<AppData>(&raw)?)
    }

    fn save(&self, data: &AppData) -> Result<(), AppError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }

        let body = serde_json::to_string_pretty(data)?;
        fs::write(&self.path, body)?;
        Ok(())
    }
}

impl Project {
    fn new(name: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            documents: Vec::new(),
            tasks: Vec::new(),
            chat_history: Vec::new(),
        }
    }
}

impl Document {
    fn new(title: impl Into<String>, kind: DocumentKind, markdown: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            title: title.into(),
            kind,
            markdown: markdown.into(),
            updated_at: Utc::now(),
        }
    }
}

impl DocumentKind {
    const ALL: [DocumentKind; 7] = [
        DocumentKind::Prd,
        DocumentKind::TechnicalArchitecture,
        DocumentKind::DesignSpecification,
        DocumentKind::DetailedSpec,
        DocumentKind::TaskBreakdown,
        DocumentKind::ImplementationPlan,
        DocumentKind::Note,
    ];

    fn as_str(&self) -> &'static str {
        match self {
            DocumentKind::Prd => "PRD",
            DocumentKind::TechnicalArchitecture => "Technical Architecture",
            DocumentKind::DesignSpecification => "Design Spec",
            DocumentKind::DetailedSpec => "Detailed Spec",
            DocumentKind::TaskBreakdown => "Task Breakdown",
            DocumentKind::ImplementationPlan => "Implementation Plan",
            DocumentKind::Note => "Note",
        }
    }
}

impl Task {
    fn new(title: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            title: title.into(),
            status: TaskStatus::Todo,
            created_at: Utc::now(),
            completed_at: None,
        }
    }

    fn set_status(&mut self, status: TaskStatus) {
        let was_done = self.status == TaskStatus::Done;
        self.status = status;

        if self.status == TaskStatus::Done && !was_done {
            self.completed_at = Some(Utc::now());
        }

        if self.status != TaskStatus::Done {
            self.completed_at = None;
        }
    }
}

struct NotabeneApp {
    storage: Storage,
    data: AppData,
    selected_project: Option<Uuid>,
    selected_doc: Option<Uuid>,
    new_project_name: String,
    new_task_title: String,
    chat_input: String,
    markdown_preview_html: String,
    last_error: Option<String>,
}

impl NotabeneApp {
    fn new() -> Self {
        let storage = Storage::new();
        let mut data = storage.load().unwrap_or_default();

        if data.projects.is_empty() && data.ungrouped_documents.is_empty() {
            data.projects.push(Project::new("My First Project"));
        }

        let selected_project = data.projects.first().map(|p| p.id);

        let mut app = Self {
            storage,
            data,
            selected_project,
            selected_doc: None,
            new_project_name: String::new(),
            new_task_title: String::new(),
            chat_input: String::new(),
            markdown_preview_html: String::new(),
            last_error: None,
        };

        if let Some((doc_id, markdown)) = app
            .active_documents()
            .first()
            .map(|doc| (doc.id, doc.markdown.clone()))
        {
            app.selected_doc = Some(doc_id);
            app.markdown_preview_html = markdown_to_html(&markdown);
        }

        app
    }

    fn active_project_index(&self) -> Option<usize> {
        self.selected_project.and_then(|id| {
            self.data
                .projects
                .iter()
                .position(|project| project.id == id)
        })
    }

    fn active_documents(&self) -> &[Document] {
        if let Some(idx) = self.active_project_index() {
            &self.data.projects[idx].documents
        } else {
            &self.data.ungrouped_documents
        }
    }

    fn active_documents_mut(&mut self) -> &mut Vec<Document> {
        if let Some(idx) = self.active_project_index() {
            &mut self.data.projects[idx].documents
        } else {
            &mut self.data.ungrouped_documents
        }
    }

    fn active_tasks(&self) -> &[Task] {
        if let Some(idx) = self.active_project_index() {
            &self.data.projects[idx].tasks
        } else {
            &self.data.ungrouped_tasks
        }
    }

    fn active_tasks_mut(&mut self) -> &mut Vec<Task> {
        if let Some(idx) = self.active_project_index() {
            &mut self.data.projects[idx].tasks
        } else {
            &mut self.data.ungrouped_tasks
        }
    }

    fn active_chat(&self) -> &[ChatMessage] {
        if let Some(idx) = self.active_project_index() {
            &self.data.projects[idx].chat_history
        } else {
            &self.data.ungrouped_chat
        }
    }

    fn active_chat_mut(&mut self) -> &mut Vec<ChatMessage> {
        if let Some(idx) = self.active_project_index() {
            &mut self.data.projects[idx].chat_history
        } else {
            &mut self.data.ungrouped_chat
        }
    }

    fn active_doc_index(&self) -> Option<usize> {
        self.selected_doc
            .and_then(|id| self.active_documents().iter().position(|doc| doc.id == id))
    }

    fn active_project_name(&self) -> String {
        if let Some(idx) = self.active_project_index() {
            self.data.projects[idx].name.clone()
        } else {
            "Ungrouped Notes".to_string()
        }
    }

    fn persist(&mut self, detail: impl Into<String>) {
        let detail = detail.into();
        self.data.sync.pending_changes += 1;
        self.data.activity_log.push(ActivityEntry {
            id: Uuid::new_v4(),
            timestamp: Utc::now(),
            detail,
        });

        if let Err(err) = self.storage.save(&self.data) {
            self.last_error = Some(err.to_string());
        } else {
            self.last_error = None;
        }
    }

    fn ensure_selected_document(&mut self) {
        if self.active_doc_index().is_some() {
            return;
        }

        if let Some((doc_id, markdown)) = self
            .active_documents()
            .first()
            .map(|doc| (doc.id, doc.markdown.clone()))
        {
            self.selected_doc = Some(doc_id);
            self.markdown_preview_html = markdown_to_html(&markdown);
        } else {
            self.selected_doc = None;
            self.markdown_preview_html.clear();
        }
    }

    fn add_document(&mut self, kind: DocumentKind, prompt: Option<&str>) {
        let title = format!(
            "{} - {}",
            kind.as_str(),
            Utc::now().format("%Y-%m-%d %H:%M")
        );
        let markdown = template_for_kind(&kind, &self.active_project_name(), prompt.unwrap_or(""));
        let doc = Document::new(title, kind, markdown);
        let doc_id = doc.id;
        self.active_documents_mut().push(doc);
        self.selected_doc = Some(doc_id);
        self.ensure_selected_document();
        self.persist("Created document");
    }

    fn add_project(&mut self) {
        let name = self.new_project_name.trim();
        if name.is_empty() {
            return;
        }

        let project = Project::new(name);
        self.selected_project = Some(project.id);
        self.data.projects.push(project);
        self.new_project_name.clear();
        self.selected_doc = None;
        self.ensure_selected_document();
        self.persist("Created project");
    }

    fn add_task(&mut self) {
        let title = self.new_task_title.trim().to_string();
        if title.is_empty() {
            return;
        }

        self.active_tasks_mut().push(Task::new(title));
        self.new_task_title.clear();
        self.persist("Added task");
    }

    fn sync_now(&mut self) {
        self.data.sync.last_synced_at = Some(Utc::now());
        self.data.sync.pending_changes = 0;
        self.persist("Local data sync executed");
    }

    fn handle_chat_send(&mut self) {
        let prompt = self.chat_input.trim().to_string();
        if prompt.is_empty() {
            return;
        }

        self.active_chat_mut().push(ChatMessage {
            role: ChatRole::User,
            content: prompt.clone(),
            timestamp: Utc::now(),
        });

        let project_name = self.active_project_name();
        let existing_titles: Vec<String> = self
            .active_documents()
            .iter()
            .map(|doc| doc.title.clone())
            .collect();

        let outcome = generate_assistant_outcome(&project_name, &prompt, &existing_titles);

        self.active_chat_mut().push(ChatMessage {
            role: ChatRole::Assistant,
            content: outcome.response,
            timestamp: Utc::now(),
        });

        for generated in outcome.documents {
            let doc_id = generated.id;
            self.active_documents_mut().push(generated);
            self.selected_doc = Some(doc_id);
        }

        for task in outcome.tasks {
            self.active_tasks_mut().push(task);
        }

        self.chat_input.clear();
        self.ensure_selected_document();
        self.persist("AI brainstorming update");
    }

    fn export_document(&mut self, document: &Document, format: ExportFormat, ctx: &Context) {
        let (extension, body) = match format {
            ExportFormat::Markdown => ("md", document.markdown.clone()),
            ExportFormat::Html => ("html", markdown_to_html(&document.markdown)),
            ExportFormat::Pdf => {
                match save_pdf_from_markdown(
                    &document.markdown,
                    &default_export_path(&document.title, "pdf"),
                ) {
                    Ok(path) => {
                        self.persist(format!("Exported PDF: {}", path.display()));
                    }
                    Err(err) => self.last_error = Some(err.to_string()),
                }
                return;
            }
        };

        let path = default_export_path(&document.title, extension);
        if let Err(err) = fs::write(&path, body) {
            self.last_error = Some(err.to_string());
            return;
        }

        self.persist(format!("Exported {}: {}", extension, path.display()));
        ctx.copy_text(path.display().to_string());
    }
}

impl eframe::App for NotabeneApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("top-bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Notabene - Offline Project Notes");
                ui.separator();
                ui.label("Status: Offline-first local storage active");
                if ui.button("Sync now").clicked() {
                    self.sync_now();
                }
                if let Some(last_sync) = self.data.sync.last_synced_at {
                    ui.label(format!(
                        "Last sync: {}",
                        last_sync.format("%Y-%m-%d %H:%M:%S UTC")
                    ));
                }
                ui.label(format!(
                    "Pending changes: {}",
                    self.data.sync.pending_changes
                ));
            });
            if let Some(err) = &self.last_error {
                ui.colored_label(egui::Color32::RED, err);
            }
        });

        egui::SidePanel::left("navigation").show(ctx, |ui| {
            ui.heading("Projects");
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut self.new_project_name);
                if ui.button("Add").clicked() {
                    self.add_project();
                }
            });

            if ui
                .selectable_label(self.selected_project.is_none(), "Ungrouped")
                .clicked()
            {
                self.selected_project = None;
                self.ensure_selected_document();
            }

            let project_entries: Vec<(Uuid, String)> = self
                .data
                .projects
                .iter()
                .map(|project| (project.id, project.name.clone()))
                .collect();
            for (project_id, project_name) in project_entries {
                let is_selected = self.selected_project == Some(project_id);
                if ui.selectable_label(is_selected, project_name).clicked() {
                    self.selected_project = Some(project_id);
                    self.ensure_selected_document();
                }
            }

            ui.separator();
            ui.heading("Documents");
            ComboBox::from_label("New document type")
                .selected_text("Choose type")
                .show_ui(ui, |ui| {
                    for kind in DocumentKind::ALL {
                        if ui.button(kind.as_str()).clicked() {
                            self.add_document(kind, None);
                            ui.close();
                        }
                    }
                });

            ScrollArea::vertical().show(ui, |ui| {
                let doc_entries: Vec<(Uuid, String, String)> = self
                    .active_documents()
                    .iter()
                    .map(|doc| (doc.id, doc.title.clone(), doc.markdown.clone()))
                    .collect();

                for (doc_id, doc_title, doc_markdown) in doc_entries {
                    let selected = self.selected_doc == Some(doc_id);
                    if ui.selectable_label(selected, doc_title).clicked() {
                        self.selected_doc = Some(doc_id);
                        self.markdown_preview_html = markdown_to_html(&doc_markdown);
                    }
                }
            });
        });

        egui::SidePanel::right("assistant")
            .resizable(true)
            .show(ctx, |ui| {
                ui.heading("AI Brainstorming Assistant");
                ui.label("Maintains context and generates structured project docs in markdown.");

                ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    for message in self.active_chat() {
                        let role = match message.role {
                            ChatRole::User => "You",
                            ChatRole::Assistant => "Assistant",
                        };
                        ui.group(|ui| {
                            ui.label(format!(
                                "{} @ {}",
                                role,
                                message.timestamp.format("%H:%M:%S")
                            ));
                            ui.label(&message.content);
                        });
                    }
                });

                ui.add(TextEdit::multiline(&mut self.chat_input).desired_rows(4));
                if ui.button("Send + Generate Docs").clicked() {
                    self.handle_chat_send();
                }

                ui.separator();
                ui.heading("Task View");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut self.new_task_title);
                    if ui.button("Add Task").clicked() {
                        self.add_task();
                    }
                });

                let total_tasks = self.active_tasks().len();
                let completed_tasks = self
                    .active_tasks()
                    .iter()
                    .filter(|task| task.status == TaskStatus::Done)
                    .count();
                let progress = if total_tasks == 0 {
                    0.0
                } else {
                    completed_tasks as f32 / total_tasks as f32
                };

                ui.add(
                    ProgressBar::new(progress)
                        .show_percentage()
                        .text(format!("{completed_tasks}/{total_tasks} completed")),
                );

                ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                    let mut changed_any = false;
                    let mut completion_logs = Vec::new();
                    for task in self.active_tasks_mut().iter_mut() {
                        ui.horizontal(|ui| {
                            let mut done = task.status == TaskStatus::Done;
                            if ui.checkbox(&mut done, &task.title).changed() {
                                task.set_status(if done {
                                    TaskStatus::Done
                                } else {
                                    TaskStatus::Todo
                                });
                                changed_any = true;
                                if done {
                                    completion_logs.push(format!("Task completed: {}", task.title));
                                }
                            }

                            ComboBox::from_id_salt(task.id)
                                .selected_text(match task.status {
                                    TaskStatus::Todo => "Todo",
                                    TaskStatus::InProgress => "In Progress",
                                    TaskStatus::Done => "Done",
                                })
                                .show_ui(ui, |ui| {
                                    if ui.button("Todo").clicked() {
                                        task.set_status(TaskStatus::Todo);
                                        changed_any = true;
                                    }
                                    if ui.button("In Progress").clicked() {
                                        task.set_status(TaskStatus::InProgress);
                                        changed_any = true;
                                    }
                                    if ui.button("Done").clicked() {
                                        task.set_status(TaskStatus::Done);
                                        changed_any = true;
                                        completion_logs.push(format!(
                                            "Task completed via status: {}",
                                            task.title
                                        ));
                                    }
                                });

                            if let Some(done_at) = task.completed_at {
                                ui.label(format!("Done @ {}", done_at.format("%Y-%m-%d %H:%M")));
                            }
                        });
                    }

                    if changed_any {
                        for log in completion_logs {
                            self.data.activity_log.push(ActivityEntry {
                                id: Uuid::new_v4(),
                                timestamp: Utc::now(),
                                detail: log,
                            });
                        }
                        self.persist("Updated task status");
                    }
                });

                ui.separator();
                ui.heading("Activity Log");
                ScrollArea::vertical().show(ui, |ui| {
                    for entry in self.data.activity_log.iter().rev().take(100) {
                        ui.label(format!(
                            "{} - {}",
                            entry.timestamp.format("%Y-%m-%d %H:%M:%S"),
                            entry.detail
                        ));
                    }
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            self.ensure_selected_document();
            if let Some(doc_idx) = self.active_doc_index() {
                let mut changed = false;
                let current_doc = self.active_documents()[doc_idx].clone();
                let mut draft_title = current_doc.title.clone();
                let mut draft_markdown = current_doc.markdown.clone();

                ui.heading("Markdown Editor + Live Preview");
                if ui.text_edit_singleline(&mut draft_title).changed() {
                    changed = true;
                }

                ui.horizontal(|ui| {
                    ui.label(format!("Type: {}", current_doc.kind.as_str()));
                    ui.label(format!(
                        "Updated: {}",
                        current_doc.updated_at.format("%Y-%m-%d %H:%M")
                    ));
                });

                ui.columns(2, |columns| {
                    if columns[0]
                        .add(TextEdit::multiline(&mut draft_markdown).desired_rows(30))
                        .changed()
                    {
                        changed = true;
                    }

                    self.markdown_preview_html = markdown_to_html(&draft_markdown);
                    columns[1].heading("Live HTML Preview");
                    ScrollArea::vertical().show(&mut columns[1], |ui| {
                        ui.label(&self.markdown_preview_html);
                    });
                });

                if changed {
                    if let Some(doc) = self.active_documents_mut().get_mut(doc_idx) {
                        doc.title = draft_title;
                        doc.markdown = draft_markdown;
                        doc.updated_at = Utc::now();
                    }
                    self.persist("Edited markdown document");
                }

                let snapshot = self.active_documents()[doc_idx].clone();
                ui.horizontal(|ui| {
                    if ui.button("Export .md").clicked() {
                        self.export_document(&snapshot, ExportFormat::Markdown, ctx);
                    }
                    if ui.button("Export .html").clicked() {
                        self.export_document(&snapshot, ExportFormat::Html, ctx);
                    }
                    if ui.button("Export .pdf").clicked() {
                        self.export_document(&snapshot, ExportFormat::Pdf, ctx);
                    }
                    if ui.button("Share (copy markdown)").clicked() {
                        ctx.copy_text(snapshot.markdown.clone());
                        self.persist("Copied markdown content for sharing");
                    }
                });
            } else {
                ui.heading("No document selected");
                ui.label("Create a new document from the left panel or ask the AI assistant to generate a full project planning pack.");
            }
        });
    }
}

fn markdown_to_html(markdown: &str) -> String {
    let parser = Parser::new(markdown);
    let mut html_output = String::new();
    html::push_html(&mut html_output, parser);
    html_output
}

fn template_for_kind(kind: &DocumentKind, project_name: &str, prompt: &str) -> String {
    let core = format!(
        "# {} - {}\n\n## Context\n{}\n\n## Scope\n- Define objective\n- Define milestones\n\n## Notes\n- Add details here\n",
        kind.as_str(),
        project_name,
        if prompt.is_empty() {
            "New planning document"
        } else {
            prompt
        }
    );

    match kind {
        DocumentKind::TaskBreakdown => {
            format!(
                "{}\n## Tasks\n- [ ] Discovery and requirements\n- [ ] Architecture and design\n- [ ] Implementation\n- [ ] Testing and release\n",
                core
            )
        }
        DocumentKind::ImplementationPlan => {
            format!(
                "{}\n## Phases\n1. Design\n2. Build\n3. Verify\n4. Release\n",
                core
            )
        }
        _ => core,
    }
}

fn generate_assistant_outcome(
    project_name: &str,
    prompt: &str,
    existing_titles: &[String],
) -> AssistantOutcome {
    let mut documents = Vec::new();

    for kind in DocumentKind::ALL {
        if matches!(kind, DocumentKind::Note) {
            continue;
        }

        let title = format!("{} - {}", kind.as_str(), project_name);
        if existing_titles.iter().any(|existing| existing == &title) {
            continue;
        }

        documents.push(Document::new(
            title,
            kind.clone(),
            template_for_kind(&kind, project_name, prompt),
        ));
    }

    let tasks = vec![
        Task::new("Review generated PRD"),
        Task::new("Validate architecture assumptions"),
        Task::new("Prioritize implementation milestones"),
    ];

    AssistantOutcome {
        response: format!(
            "I analyzed your request and generated structured markdown docs (PRD, architecture, design, detailed spec, task breakdown, implementation plan) for '{project_name}'. I also created starter tasks linked to the generated plan.",
        ),
        documents,
        tasks,
    }
}

struct AssistantOutcome {
    response: String,
    documents: Vec<Document>,
    tasks: Vec<Task>,
}

fn sanitize_file_stem(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

fn default_export_path(title: &str, extension: &str) -> PathBuf {
    let file_name = format!("{}.{}", sanitize_file_stem(title), extension);
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(file_name)
}

fn save_pdf_from_markdown(markdown: &str, path: &Path) -> Result<PathBuf, AppError> {
    let html = markdown_to_html(markdown);
    let printable = html.replace('<', " ").replace('>', " ");

    let (doc, page1, layer1) = PdfDocument::new("Notabene Export", Mm(210.0), Mm(297.0), "Layer1");
    let current_layer = doc.get_page(page1).get_layer(layer1);
    let font = doc
        .add_builtin_font(BuiltinFont::Helvetica)
        .map_err(|err| AppError::Pdf(err.to_string()))?;

    current_layer.use_text(
        printable.chars().take(3000).collect::<String>(),
        11.0,
        Mm(10.0),
        Mm(287.0),
        &font,
    );

    let file = fs::File::create(path)?;
    let mut writer = BufWriter::new(file);
    doc.save(&mut writer)
        .map_err(|err| AppError::Pdf(err.to_string()))?;

    Ok(path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn markdown_conversion_outputs_html() {
        let markdown = "# Title\n\n- Item";
        let html = markdown_to_html(markdown);

        assert!(html.contains("<h1>Title</h1>"));
        assert!(html.contains("<li>Item</li>"));
    }

    #[test]
    fn task_completion_adds_timestamp() {
        let mut task = Task::new("Done task");
        assert!(task.completed_at.is_none());

        task.set_status(TaskStatus::Done);
        assert!(task.completed_at.is_some());

        task.set_status(TaskStatus::Todo);
        assert!(task.completed_at.is_none());
    }

    #[test]
    fn assistant_generates_core_documents() {
        let outcome = generate_assistant_outcome("Alpha", "build an app", &[]);
        let kinds: Vec<&'static str> = outcome
            .documents
            .iter()
            .map(|document| document.kind.as_str())
            .collect();

        assert!(kinds.contains(&"PRD"));
        assert!(kinds.contains(&"Technical Architecture"));
        assert!(kinds.contains(&"Design Spec"));
        assert!(kinds.contains(&"Detailed Spec"));
        assert!(kinds.contains(&"Task Breakdown"));
        assert!(kinds.contains(&"Implementation Plan"));
        assert!(!outcome.tasks.is_empty());
    }

    #[test]
    fn storage_roundtrip_persists_data() {
        let dir = tempdir().expect("create temp dir");
        let file_path = dir.path().join("data.json");
        let storage = Storage::with_path(file_path.clone());

        let mut data = AppData::default();
        data.projects.push(Project::new("Sample"));

        storage.save(&data).expect("save should succeed");
        let loaded = storage.load().expect("load should succeed");

        assert_eq!(loaded.projects.len(), 1);
        assert!(file_path.exists());
    }
}
