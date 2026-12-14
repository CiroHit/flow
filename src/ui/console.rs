use std::io::{self, Write};
use std::time::Instant;

use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::runners::RunEvent;
use crate::ui::{color, format_turn_banner};

pub fn spawn_console_renderer(mut rx: mpsc::Receiver<RunEvent>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut in_thinking = false;
        let mut think_count: usize = 0;
        let mut in_text = false;
        let mut last_turn_at: Option<Instant> = None;

        let end_thinking = |in_thinking: &mut bool, think_count: &mut usize| {
            if *in_thinking {
                println!();
                let _ = io::stdout().flush();
                *in_thinking = false;
                *think_count = 0;
            }
        };

        while let Some(ev) = rx.recv().await {
            match ev {
                RunEvent::TurnStart => {
                    end_thinking(&mut in_thinking, &mut think_count);
                    if in_text {
                        println!();
                        in_text = false;
                    }
                    let now = Instant::now();
                    let prev = last_turn_at.map(|t| now.saturating_duration_since(t));
                    last_turn_at = Some(now);
                    println!("{}", color::dim(&format_turn_banner(prev)));
                }
                RunEvent::Thinking => {
                    if !in_thinking {
                        if in_text {
                            println!();
                            in_text = false;
                        }
                        print!("{}", color::dim("[thinking"));
                        let _ = io::stdout().flush();
                        in_thinking = true;
                        think_count = 0;
                    }
                    think_count += 1;
                    if think_count.is_multiple_of(25) {
                        print!("{}", color::dim("."));
                        let _ = io::stdout().flush();
                    }
                }
                RunEvent::TextDelta(delta) => {
                    end_thinking(&mut in_thinking, &mut think_count);
                    print!("{delta}");
                    let _ = io::stdout().flush();
                    in_text = true;
                }
                RunEvent::ToolStart { tool, hint } => {
                    end_thinking(&mut in_thinking, &mut think_count);
                    if in_text {
                        println!();
                        in_text = false;
                    }
                    match hint {
                        Some(h) => println!("{}", color::tool(&format!("> [{tool}] ({h})"))),
                        None => println!("{}", color::tool(&format!("> [{tool}]"))),
                    }
                }
                RunEvent::ToolEnd { tool, is_error } => {
                    if is_error {
                        end_thinking(&mut in_thinking, &mut think_count);
                        eprintln!("{}", color::err(&format!("  ! [{tool}] error")));
                    }
                }
                RunEvent::Error(msg) => {
                    end_thinking(&mut in_thinking, &mut think_count);
                    eprintln!("\n{}", color::err(&format!("[error] {msg}")));
                }
                RunEvent::Info(line) => {
                    end_thinking(&mut in_thinking, &mut think_count);
                    println!("{line}");
                }
            }
        }

        end_thinking(&mut in_thinking, &mut think_count);
        if in_text {
            println!();
            let _ = io::stdout().flush();
        }
    })
}
