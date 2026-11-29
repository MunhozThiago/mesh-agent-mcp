use anyhow::{Context, Result, bail};
use clap::Parser;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Terminal,
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table, TableState},
};
use reqwest::Client;
use serde::Deserialize;
use std::{io, time::Duration};

#[derive(Debug, Parser)]
#[command(about = "Read-only terminal UI for mesh providers exposed by meshctld")]
struct Args {
    #[arg(long, env = "MESHCTL_URL", default_value = "http://127.0.0.1:7434")]
    url: String,
    #[arg(long, env = "MESHCTL_TOKEN", hide_env_values = true)]
    token: Option<String>,
    #[arg(long, default_value_t = 5)]
    refresh_seconds: u64,
}

#[derive(Debug, Deserialize, Clone)]
struct Radio {
    id: u64,
    name: String,
    address: String,
    kind: String,
    link: String,
    enabled: bool,
}

#[derive(Clone)]
struct MeshctlClient {
    http: Client,
    base: String,
    token: Option<String>,
}

impl MeshctlClient {
    fn new(args: &Args) -> Result<Self> {
        let base = args.url.trim_end_matches('/').to_owned();
        let parsed = reqwest::Url::parse(&base).context("invalid meshctl URL")?;
        if !matches!(parsed.scheme(), "http" | "https") {
            bail!("meshctl URL must use http or https")
        }
        Ok(Self {
            http: Client::builder().timeout(Duration::from_secs(10)).build()?,
            base,
            token: args.token.clone(),
        })
    }

    async fn radios(&self) -> Result<Vec<Radio>> {
        let mut request = self.http.get(format!("{}/api/v1/radios", self.base));
        if let Some(token) = &self.token {
            request = request.header("x-meshctl-token", token);
        }
        let response = request.send().await.context("requesting radios")?;
        let status = response.status();
        let body = response.text().await.context("reading radios response")?;
        if !status.is_success() {
            bail!("meshctl returned {status}: {body}")
        }
        serde_json::from_str(&body).context("decoding radios response")
    }
}

struct App {
    client: MeshctlClient,
    radios: Vec<Radio>,
    error: Option<String>,
    selected: usize,
    last_refresh: std::time::Instant,
    refresh_every: Duration,
}

impl App {
    async fn refresh(&mut self) {
        match self.client.radios().await {
            Ok(radios) => {
                self.radios = radios;
                self.error = None;
                self.selected = self.selected.min(self.radios.len().saturating_sub(1));
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        self.last_refresh = std::time::Instant::now();
    }

    fn draw(&self, frame: &mut ratatui::Frame) {
        let layout = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(5),
                Constraint::Length(2),
            ])
            .split(frame.area());
        let title = Paragraph::new(Line::from(vec![
            Span::styled(
                " mesh-agent-mcp ",
                Style::default()
                    .fg(Color::Green)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("provider monitor"),
        ]))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title("Mesh Agent TUI"),
        );
        frame.render_widget(title, layout[0]);

        let rows = self.radios.iter().map(|radio| {
            Row::new(vec![
                Cell::from(radio.id.to_string()),
                Cell::from(radio.name.clone()),
                Cell::from(radio.kind.clone()),
                Cell::from(radio.address.clone()),
                Cell::from(if radio.enabled {
                    radio.link.clone()
                } else {
                    "disabled".into()
                }),
            ])
        });
        let table = Table::new(
            rows,
            [
                Constraint::Length(6),
                Constraint::Min(20),
                Constraint::Length(14),
                Constraint::Min(24),
                Constraint::Length(14),
            ],
        )
        .header(
            Row::new(["ID", "Name", "Provider", "Address", "Link"])
                .style(Style::default().add_modifier(Modifier::BOLD)),
        )
        .row_highlight_style(Style::default().bg(Color::DarkGray))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title("Configured radios"),
        );
        let mut state = TableState::default();
        if !self.radios.is_empty() {
            state.select(Some(self.selected));
        }
        frame.render_stateful_widget(table, layout[1], &mut state);

        let footer = self.error.as_deref().map_or_else(
            || " q quit   r refresh   ↑/↓ select ".to_owned(),
            |error| format!(" ERROR: {error}   |   q quit   r retry "),
        );
        frame.render_widget(Paragraph::new(footer), layout[2]);
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let client = MeshctlClient::new(&args)?;
    let mut app = App {
        client,
        radios: Vec::new(),
        error: None,
        selected: 0,
        last_refresh: std::time::Instant::now() - Duration::from_secs(args.refresh_seconds),
        refresh_every: Duration::from_secs(args.refresh_seconds.max(1)),
    };
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let result = run(&mut app).await;
    disable_raw_mode()?;
    execute!(stdout, LeaveAlternateScreen)?;
    result
}

async fn run(app: &mut App) -> Result<()> {
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;
    loop {
        if app.last_refresh.elapsed() >= app.refresh_every {
            app.refresh().await;
        }
        terminal.draw(|frame| app.draw(frame))?;
        if event::poll(Duration::from_millis(100))?
            && let Event::Key(key) = event::read()?
        {
            if key.kind != KeyEventKind::Press {
                continue;
            }
            match key.code {
                KeyCode::Char('q') | KeyCode::Esc => break,
                KeyCode::Char('r') => app.refresh().await,
                KeyCode::Down => {
                    app.selected = (app.selected + 1).min(app.radios.len().saturating_sub(1))
                }
                KeyCode::Up => app.selected = app.selected.saturating_sub(1),
                _ => {}
            }
        }
    }
    Ok(())
}
