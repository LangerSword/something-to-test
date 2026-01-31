use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::{Backend, CrosstermBackend},
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Paragraph, Sparkline, Cell, Row, Table, Gauge, TableState},
    Terminal,
};
use std::{io, time::{Duration, Instant}};
use sysinfo::System;

// AppState: The "Soul" of Specter
struct AppState {
    sys: System,
    cpu_history: Vec<u64>,
    mem_used: u64,
    mem_total: u64,
    processes: Vec<(i32, String, f64)>,
    os_name: String,
    table_state: TableState,
}

impl AppState {
    fn new() -> Self {
        let mut sys = System::new_all();
        sys.refresh_all();
        
        let os_name = System::name().unwrap_or_else(|| "Unknown Spirit".to_string());
        let os_version = System::os_version().unwrap_or_else(|| "".to_string());
        let full_os = format!("{} {}", os_name, os_version);

        let mut state = TableState::default();
        state.select(Some(0));

        Self {
            sys,
            cpu_history: vec![0; 100],
            mem_used: 0,
            mem_total: 0,
            processes: Vec::new(),
            os_name: full_os,
            table_state: state,
        }
    }

    fn tick(&mut self) {
        // High-efficiency refresh: Only refresh what we need
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes();

        let global_cpu = self.sys.global_cpu_info().cpu_usage() as u64;
        self.cpu_history.push(global_cpu);
        if self.cpu_history.len() > 100 { self.cpu_history.remove(0); }

        self.mem_used = self.sys.used_memory() / 1024 / 1024;
        self.mem_total = self.sys.total_memory() / 1024 / 1024;

        let mut procs: Vec<(i32, String, f64)> = self.sys.processes()
            .iter()
            .map(|(pid, p)| (pid.as_u32() as i32, p.name().to_string(), p.cpu_usage() as f64))
            .collect();

        // Sort by CPU usage and show top spirits
        procs.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        procs.truncate(20); 
        self.processes = procs;
    }

    fn next(&mut self) {
        let i = match self.table_state.selected() {
            Some(i) => if i >= self.processes.len().saturating_sub(1) { 0 } else { i + 1 },
            None => 0,
        };
        self.table_state.select(Some(i));
    }

    fn previous(&mut self) {
        let i = match self.table_state.selected() {
            Some(i) => if i == 0 { self.processes.len().saturating_sub(1) } else { i - 1 },
            None => 0,
        };
        self.table_state.select(Some(i));
    }

    fn kill_selected(&self) {
        if let Some(i) = self.table_state.selected() {
            if let Some(proc) = self.processes.get(i) {
                let pid = proc.0;
                // Exorcise: Direct syscall via libc to send SIGKILL (9)
                unsafe { libc::kill(pid, 9); }
            }
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 1. Setup Terminal
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    // 2. Initialize App
    let mut app = AppState::new();
    let res = run_app(&mut terminal, &mut app);

    // 3. Graceful Cleanup
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen, DisableMouseCapture)?;
    terminal.show_cursor()?;

    if let Err(err) = res {
        eprintln!("Specter Error: {}", err);
    }
    Ok(())
}

fn run_app<B: Backend>(terminal: &mut Terminal<B>, app: &mut AppState) -> io::Result<()> {
    let tick_rate = Duration::from_millis(1000); // 1-second refresh
    let mut last_tick = Instant::now();

    loop {
        // UI DRAWING
        terminal.draw(|f| {
            let size = f.size();
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .margin(1)
                .constraints([
                    Constraint::Length(3),  // Header
                    Constraint::Length(10), // CPU Graph
                    Constraint::Length(3),  // RAM Gauge
                    Constraint::Min(5),     // Table
                ]).split(size);

            // Header
            let header = Paragraph::new(format!(" SPECTER | OS: {} | 'q' to release spirit ", app.os_name))
                .style(Style::default().fg(Color::Red).add_modifier(Modifier::BOLD))
                .block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(Color::DarkGray)));
            f.render_widget(header, chunks[0]);

            // CPU Graph
            let cpu_spark = Sparkline::default()
                .block(Block::default().title(" CPU LOAD ").borders(Borders::ALL).border_style(Style::default().fg(Color::Red)))
                .data(&app.cpu_history)
                .style(Style::default().fg(Color::Red));
            f.render_widget(cpu_spark, chunks[1]);

            // Memory Gauge
            let mem_perc = if app.mem_total > 0 { ((app.mem_used as f64 / app.mem_total as f64) * 100.0) as u16 } else { 0 };
            let mem_gauge = Gauge::default()
                .block(Block::default().title(" MEMORY USAGE ").borders(Borders::ALL).border_style(Style::default().fg(Color::DarkGray)))
                .gauge_style(Style::default().fg(Color::Red).bg(Color::Black))
                .percent(mem_perc)
                .label(format!("{}/{} MB ({}%)", app.mem_used, app.mem_total, mem_perc));
            f.render_widget(mem_gauge, chunks[2]);

            // Process Table
            let rows = app.processes.iter().map(|item| {
                let cells = vec![
                    Cell::from(item.0.to_string()),
                    Cell::from(item.1.clone()),
                    Cell::from(format!("{:.1}%", item.2)),
                ];
                let row_style = if item.2 > 15.0 { Style::default().fg(Color::Red) } else { Style::default().fg(Color::White) };
                Row::new(cells).style(row_style)
            });

            let widths = [Constraint::Percentage(20), Constraint::Percentage(50), Constraint::Percentage(30)];
            let table = Table::new(rows, widths)
                .header(Row::new(vec!["PID", "NAME", "CPU %"]).style(Style::default().bg(Color::DarkGray)).height(1))
                .block(Block::default().title(" TOP SPIRITS (↑/↓: Nav, x: Kill) ").borders(Borders::ALL).border_style(Style::default().fg(Color::DarkGray)))
                .highlight_style(Style::default().bg(Color::Red).fg(Color::Black).add_modifier(Modifier::BOLD));

            f.render_stateful_widget(table, chunks[3], &mut app.table_state);
        })?;

        // EVENT POLLING (Timeout prevents CPU spikes)
        let timeout = tick_rate.checked_sub(last_tick.elapsed()).unwrap_or_else(|| Duration::from_secs(0));
        
        if event::poll(timeout)? {
            if let Event::Key(key) = event::read()? {
                match key.code {
                    KeyCode::Char('q') => return Ok(()),
                    KeyCode::Char('x') => app.kill_selected(),
                    KeyCode::Down | KeyCode::Char('j') => app.next(),
                    KeyCode::Up | KeyCode::Char('k') => app.previous(),
                    _ => {}
                }
            }
        }

        // UPDATE STATE ONLY ON TICK
        if last_tick.elapsed() >= tick_rate {
            app.tick();
            last_tick = Instant::now();
        }
    }
}
