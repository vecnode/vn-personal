//! IA, Bibliografia, Rede, Sistema and Tarefas.

use std::path::Path;

use egui::{RichText, Ui};

use vnp_core::state::{AiStatus, BibState, DockerState, GitReport, Load, SysFacts};
use vnp_core::system::{format_bytes, percent};

use crate::action::Action;
use crate::app::{Confirm, Window};
use crate::theme;
use crate::widgets::{self, Column, Kpi, Tone};
use crate::world::World;

/// Ollama and the conversation.
pub fn ai(window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    let mut actions = Vec::new();
    match &world.ai.status {
        AiStatus::Unknown => {
            if world.ai.starting {
                ui.horizontal(|ui| {
                    ui.spinner();
                    widgets::caption(ui, "A iniciar o Ollama…");
                });
            } else {
                widgets::caption(ui, "A perguntar ao Ollama…");
            }
        }
        AiStatus::Off { reason } => {
            widgets::accented_card(ui, Tone::Warn, |ui| {
                ui.label(
                    RichText::new("O Ollama não está a responder")
                        .size(theme::BODY)
                        .strong(),
                );
                widgets::caption(ui, reason);
                ui.add_space(8.0);
                if world.ai.starting {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        widgets::caption(
                            ui,
                            "A iniciar o Ollama… a primeira resposta pode demorar alguns segundos.",
                        );
                    });
                } else {
                    ui.horizontal(|ui| {
                        if widgets::primary_button(ui, "Abrir Ollama").clicked() {
                            actions.push(Action::StartOllama);
                        }
                        if widgets::button(ui, "Tentar outra vez").clicked() {
                            actions.push(Action::AiRefresh);
                        }
                    });
                }
            });
        }
        AiStatus::Ready { host, models } => {
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        widgets::micro_label(ui, "Endpoint", theme::palette(ui.ctx()).text_4);
                        widgets::path(ui, host);
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::button(ui, "Atualizar").clicked() {
                            actions.push(Action::AiRefresh);
                        }
                        let ready = models.iter().filter(|model| model.tools).count();
                        widgets::caption(
                            ui,
                            &format!("{} modelo(s) · {ready} com ferramentas", models.len()),
                        );
                    });
                });
            });
            ui.add_space(14.0);
            widgets::section(
                ui,
                "Modelo",
                None,
                Some(
                    "A conversa usa o modelo escolhido. Só os modelos com ferramentas conseguem chamar o Docker e o sistema.",
                ),
            );
            ui.horizontal_wrapped(|ui| {
                if models.is_empty() {
                    widgets::caption(ui, "Não há modelos instalados. Descarrega um abaixo.");
                }
                for model in models {
                    let selected = world.ai.selected.as_deref() == Some(model.name.as_str());
                    let label = if model.tools {
                        format!("{} · tools", model.name)
                    } else {
                        model.name.clone()
                    };
                    if widgets::chip(ui, selected, &label).clicked() {
                        actions.push(Action::AiSelectModel(model.name.clone()));
                    }
                }
            });
            ui.add_space(12.0);
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut window.pull_input)
                            .hint_text("nome do modelo, por exemplo llama3.2")
                            .desired_width(320.0)
                            .margin(egui::Margin::symmetric(9, 5)),
                    );
                    let enabled = !window.pull_input.trim().is_empty();
                    if widgets::button_enabled(ui, "Descarregar", enabled).clicked() {
                        actions.push(Action::AiPull(window.pull_input.trim().to_owned()));
                        window.pull_input.clear();
                    }
                    if let Some(pulling) = &world.ai.pulling {
                        ui.spinner();
                        widgets::caption(ui, &format!("a descarregar {pulling}…"));
                    }
                });
            });
        }
    }

    ui.add_space(18.0);
    widgets::section(
        ui,
        "Conversa",
        Some(world.active_model().unwrap_or("sem modelo")),
        Some("As chamadas a ferramentas aparecem dentro do turno que as pediu, com o resultado ao lado."),
    );
    if world.ai.turns.is_empty() {
        widgets::empty(
            ui,
            "A conversa ainda não começou",
            "Pergunta o que está a correr, o que ocupa espaço, ou o que diz um log. O modelo responde a partir das ferramentas, não de memória.",
        );
    } else {
        for turn in &world.ai.turns {
            turn_card(ui, turn);
            ui.add_space(8.0);
        }
    }
    if world.ai.busy {
        ui.horizontal(|ui| {
            ui.spinner();
            widgets::caption(ui, "O modelo está a pensar…");
        });
    }
    ui.add_space(10.0);
    widgets::card(ui, |ui| {
        ui.add(
            egui::TextEdit::multiline(&mut window.chat_input)
                .hint_text("Escreve uma mensagem…")
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::symmetric(10, 8)),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let enabled =
                !window.chat_input.trim().is_empty() && !world.ai.busy && world.active_model().is_some();
            if widgets::primary_button_enabled(ui, "Enviar", enabled).clicked() {
                actions.push(Action::AiChat(window.chat_input.trim().to_owned()));
                window.chat_input.clear();
            }
            if widgets::chip(ui, false, "limpar conversa").clicked() {
                actions.push(Action::AiReset);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                widgets::caption(ui, "Enter não envia: usa o botão.");
            });
        });
    });
    actions
}

fn turn_card(ui: &mut Ui, turn: &vnp_core::state::ChatTurn) {
    use vnp_core::state::ChatRole;
    let palette = theme::palette(ui.ctx());
    let (label, tone) = match turn.role {
        ChatRole::User => ("tu", Tone::Accent),
        ChatRole::Assistant => ("modelo", Tone::Ok),
        ChatRole::System => ("sistema", Tone::Slate),
    };
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::severity(ui, label, tone);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                widgets::caption(ui, &turn.at);
            });
        });
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(RichText::new(&turn.text).size(theme::BODY).color(palette.text))
                .wrap()
                .selectable(true),
        );
        for tool in &turn.tools {
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    RichText::new(tool)
                        .size(theme::MONO)
                        .monospace()
                        .color(palette.tool),
                )
                .wrap(),
            );
        }
    });
}

/// Zotero and the bibliography.
pub fn bibliography(window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    let mut actions = Vec::new();
    match &world.bib {
        BibState::Unknown => {
            widgets::caption(ui, "A ler o Zotero…");
        }
        BibState::NoLibrary(reason) => {
            widgets::accented_card(ui, Tone::Warn, |ui| {
                ui.label(
                    RichText::new("Não encontrei a biblioteca do Zotero")
                        .size(theme::BODY)
                        .strong(),
                );
                widgets::caption(ui, reason);
                ui.add_space(8.0);
                if widgets::button(ui, "Tentar outra vez").clicked() {
                    actions.push(Action::BibStatus);
                }
            });
        }
        BibState::Ready(report) => {
            let items = if report.items == 0 {
                "—".to_owned()
            } else {
                report.items.to_string()
            };
            widgets::kpi_tiles(
                ui,
                &[
                    Kpi {
                        label: "Entradas",
                        value: &report.entries.to_string(),
                        text: false,
                        support: Some("referências no .bib"),
                        foot: report.path.as_deref(),
                    },
                    Kpi {
                        label: "Citekeys",
                        value: &report.citekeys.to_string(),
                        text: false,
                        support: Some("fixas em citekeys.json"),
                        foot: None,
                    },
                    Kpi {
                        label: "Itens",
                        value: items.as_str(),
                        text: false,
                        support: Some("lidos do Zotero nesta sessão"),
                        foot: None,
                    },
                ],
                3,
            );
            ui.add_space(14.0);
            widgets::card(ui, |ui| {
                widgets::micro_label(ui, "Ficheiro", theme::palette(ui.ctx()).text_4);
                widgets::path(ui, report.path.as_deref().unwrap_or("—"));
                ui.add_space(4.0);
                widgets::caption(ui, &report.note);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if widgets::primary_button(ui, "Abrir .bib").clicked()
                        && let Some(path) = &report.path
                    {
                        actions.push(Action::OpenPath(path.clone()));
                    }
                    if widgets::button(ui, "Atualizar").clicked() {
                        actions.push(Action::BibStatus);
                    }
                });
            });
            ui.add_space(12.0);
            widgets::footnote(
                ui,
                "Quando a exportação chegar, só acrescenta: uma referência que desapareça do Zotero \
                 fica no ficheiro, e uma citekey nunca é reutilizada. O .bib é escrito de forma \
                 determinística, por isso um diff mostra apenas bibliografia que mudou.",
            );
            let _ = window;
        }
    }
    actions
}

/// The local network.
///
/// Two questions: is this machine on the internet, and what answers on this network. The
/// first is a button and four facts read in the process — no script and no shell; the
/// second is RustScan.
pub fn network(window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    let mut actions = Vec::new();
    let palette = theme::palette(ui.ctx());

    widgets::section(ui, "Internet", None, None);
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            if world.net.checking {
                ui.spinner();
                widgets::caption(ui, "A verificar a ligação…");
            } else if widgets::button(ui, "Verificar a internet").clicked() {
                actions.push(Action::NetCheck);
            }
            if let Some(report) = &world.net.internet {
                let (label, tone) = verdict_pill(report.verdict());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    widgets::pill(ui, label, tone);
                });
            }
        });
        match &world.net.internet {
            Some(report) => {
                ui.add_space(4.0);
                widgets::caption(ui, report.verdict().sentence());
                ui.add_space(6.0);
                fact(ui, "Adaptadores", &adapters_summary(report));
                fact(ui, "Alcance", &reach_summary(report));
                fact(ui, "Nomes", &dns_summary(report));
                fact(ui, "Tráfego", &traffic_summary(report));
            }
            None => {
                ui.add_space(4.0);
                widgets::caption(
                    ui,
                    "Liga-se a 1.1.1.1 e a 8.8.8.8 para ver se há internet e se os nomes \
                     resolvem. Não envia dados nem usa um script.",
                );
            }
        }
    });

    ui.add_space(16.0);
    widgets::section(ui, "Rede local", None, None);
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            if world.net.running {
                ui.spinner();
                widgets::caption(ui, "O RustScan está a correr…");
                if widgets::button(ui, "Parar").clicked() {
                    actions.push(Action::NetCancel);
                }
            } else {
                if widgets::primary_button(ui, "Digitalizar a rede").clicked() {
                    actions.push(Action::NetScan(String::new()));
                }
                if widgets::button(ui, "Este computador · todas as portas").clicked() {
                    actions.push(Action::NetScan("127.0.0.1".to_owned()));
                }
            }
        });
        ui.add_space(6.0);
        widgets::caption(
            ui,
            "Um clique varre os portos comuns de toda a rede local em segundos. «Este \
             computador» varre as 65535 portas da própria máquina.",
        );
    });

    ui.add_space(10.0);
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::micro_label(ui, "Outro alvo", palette.text_4);
            ui.add(
                egui::TextEdit::singleline(&mut window.net_target)
                    .hint_text("IP, CIDR ou host")
                    .desired_width(260.0)
                    .margin(egui::Margin::symmetric(9, 5)),
            );
            let target = window.net_target.trim().to_owned();
            let enabled = !target.is_empty() && !world.net.running;
            if widgets::button_enabled(ui, "65535 portas", enabled).clicked() {
                actions.push(Action::NetScan(target));
            }
        });
    });

    ui.add_space(14.0);
    if world.net.lines.is_empty() {
        widgets::empty(
            ui,
            "Ainda não há resultados",
            "Escolhe um dos botões acima. Os hosts que responderem aparecem aqui com as \
             portas abertas, e a saída completa do RustScan fica em «ver saída».",
        );
        return actions;
    }

    let hosts = vnp_core::net::parse_greppable(&world.net.lines);
    if hosts.is_empty() {
        widgets::caption(ui, "O RustScan ainda não encontrou portas abertas.");
    } else {
        widgets::section(
            ui,
            "Portas abertas",
            Some(&format!("{} host(s)", hosts.len())),
            None,
        );
        let columns = [
            Column::new("Host"),
            Column::new("Portas"),
            Column::at("Abertas", 90.0).right(),
        ];
        widgets::table(
            ui,
            &columns,
            &hosts,
            |_| false,
            |cells, host| {
                cells.strong(&host.host);
                cells.mono(&host.port_list());
                cells.total(&host.ports.len().to_string());
            },
        );
        ui.add_space(10.0);
    }

    if widgets::chip(ui, window.net_raw, "ver saída").clicked() {
        window.net_raw = !window.net_raw;
    }
    if window.net_raw {
        ui.add_space(6.0);
        widgets::card(ui, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(world.net.lines.join("\n"))
                        .size(theme::MONO)
                        .monospace()
                        .color(palette.text_2),
                )
                .wrap()
                .selectable(true),
            );
        });
    }
    actions
}

/// The pill the connectivity verdict reads as.
fn verdict_pill(verdict: vnp_core::net::Verdict) -> (&'static str, Tone) {
    use vnp_core::net::Verdict;
    match verdict {
        Verdict::Online => ("ligado", Tone::Ok),
        Verdict::DnsOnly => ("só nomes", Tone::Warn),
        Verdict::ReachOnly => ("sem nomes", Tone::Warn),
        Verdict::Offline => ("sem ligação", Tone::Danger),
    }
}

/// One labelled fact under the verdict, wrapping rather than overflowing.
fn fact(ui: &mut Ui, label: &str, value: &str) {
    let palette = theme::palette(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(label)
                .size(theme::BODY_SMALL)
                .strong()
                .color(palette.text_3),
        );
        ui.label(RichText::new(value).size(theme::BODY_SMALL).color(palette.text_2));
    });
}

fn adapters_summary(report: &vnp_core::net::Connectivity) -> String {
    let up: Vec<String> = report
        .adapters
        .iter()
        .filter_map(|adapter| {
            adapter
                .address
                .as_ref()
                .map(|address| format!("{} · {address}", adapter.name))
        })
        .collect();
    if up.is_empty() {
        "nenhum com endereço".to_owned()
    } else {
        up.join("  ·  ")
    }
}

fn reach_summary(report: &vnp_core::net::Connectivity) -> String {
    match report.probes.iter().find(|probe| probe.ok) {
        Some(probe) => format!("{} respondeu em {} ms", probe.target, probe.milliseconds),
        None => "nada respondeu em 1.1.1.1:443, 8.8.8.8:53 ou 1.1.1.1:53".to_owned(),
    }
}

fn dns_summary(report: &vnp_core::net::Connectivity) -> String {
    match &report.dns {
        Some(answer) => format!(
            "{} → {} endereço(s) em {} ms",
            answer.host,
            answer.addresses.len(),
            answer.milliseconds
        ),
        None => "nenhum nome resolveu".to_owned(),
    }
}

fn traffic_summary(report: &vnp_core::net::Connectivity) -> String {
    format!(
        "{} recebidos · {} enviados desde o arranque",
        format_bytes(report.received),
        format_bytes(report.transmitted)
    )
}

/// The machine and its git repositories.
pub fn system(window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    let mut actions = Vec::new();
    match &world.system {
        Load::Unknown | Load::Loading => {
            widgets::caption(ui, "A ler a máquina…");
        }
        Load::Failed(reason) => {
            widgets::accented_card(ui, Tone::Danger, |ui| {
                ui.label(
                    RichText::new("Não consegui ler a máquina")
                        .size(theme::BODY)
                        .strong(),
                );
                widgets::caption(ui, reason);
            });
        }
        Load::Ready(facts) => facts_block(ui, facts),
    }
    ui.add_space(18.0);
    widgets::section(
        ui,
        "Repositórios git",
        world.paths.repo.as_deref(),
        Some("O estado de cada repositório em ~/dev, e um `git pull --ff-only` quando pedires."),
    );
    ui.horizontal(|ui| {
        if widgets::primary_button(ui, "Atualizar estado").clicked() {
            actions.push(Action::GitStatus);
        }
        if widgets::button(ui, "Sincronizar todos").clicked() {
            actions.push(Action::GitSync);
        }
    });
    ui.add_space(10.0);
    match &world.git {
        Load::Unknown | Load::Loading => widgets::caption(ui, "A ler os repositórios…"),
        Load::Failed(reason) => {
            widgets::accented_card(ui, Tone::Warn, |ui| {
                widgets::caption(ui, reason);
            });
        }
        Load::Ready(report) => git_table(ui, report),
    }

    ui.add_space(18.0);
    widgets::section(
        ui,
        "Backup do GitHub",
        None,
        Some(
            "Clona ou actualiza todos os repositórios públicos de uma conta ou organização. \
             Guarda em <Ambiente de Trabalho>/git-backup-<…>; precisa de git e de curl.",
        ),
    );
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut window.github_owners)
                    .hint_text("conta ou organização, separadas por espaços")
                    .desired_width(340.0)
                    .margin(egui::Margin::symmetric(9, 5)),
            );
            let enabled = !window.github_owners.trim().is_empty() && !world.busy();
            if widgets::primary_button_enabled(ui, "Descarregar repositórios", enabled).clicked() {
                actions.push(Action::GithubSync(window.github_owners.trim().to_owned()));
            }
        });
    });
    actions
}

fn facts_block(ui: &mut Ui, facts: &SysFacts) {
    widgets::kpi_tiles(
        ui,
        &[
            Kpi {
                label: "Máquina",
                value: facts.host.as_str(),
                text: true,
                support: Some(facts.os.as_str()),
                foot: Some(&format!("kernel {}", facts.kernel)),
            },
            Kpi {
                label: "Processadores",
                value: &facts.cpu_cores.to_string(),
                text: false,
                support: Some("núcleos lógicos"),
                foot: None,
            },
            Kpi {
                label: "Memória",
                value: &format_bytes(facts.ram_used),
                text: false,
                support: Some(&format!(
                    "de {} · {}%",
                    format_bytes(facts.ram_total),
                    percent(facts.ram_used, facts.ram_total)
                )),
                foot: None,
            },
            Kpi {
                label: "Disco",
                value: &format_bytes(facts.disk_available),
                text: false,
                support: Some(&format!(
                    "livres de {} · {}% usado",
                    format_bytes(facts.disk_total),
                    percent(
                        facts.disk_total.saturating_sub(facts.disk_available),
                        facts.disk_total
                    )
                )),
                foot: None,
            },
        ],
        4,
    );
}

fn git_table(ui: &mut Ui, report: &GitReport) {
    if report.repos.is_empty() {
        widgets::empty(
            ui,
            "Nenhum repositório encontrado",
            &format!(
                "Procurei em {}. Um repositório é uma pasta com .git/.",
                report.root
            ),
        );
        return;
    }
    let columns = [
        Column::new("Repositório"),
        Column::at("Ramo", 180.0).optional(),
        Column::at("Alterações", 100.0).right(),
        Column::at("Estado", 100.0),
    ];
    widgets::table(
        ui,
        &columns,
        &report.repos,
        |_| false,
        |cells, repo| {
            cells.strong(
                Path::new(&repo.path)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or(&repo.path),
            );
            cells.mono(&repo.branch);
            cells.total(&repo.changes.to_string());
            if let Some(problem) = &repo.problem {
                let _ = problem;
                cells.pill("erro", Tone::Danger);
            } else if repo.changes == 0 {
                cells.pill("limpo", Tone::Ok);
            } else {
                cells.pill("por gravar", Tone::Warn);
            }
        },
    );
}

/// The tasks: the scripts that remain, and the ones that live in the process.
///
/// A native task shows what its last run found, right under the row — the dependency table,
/// the peripherals, the Ollama or Docker state — instead of leaving the answer in the
/// activity log. The script rows still name their file, because that is what they run.
pub fn tasks(window: &mut Window, ui: &mut Ui, world: &World) -> Vec<Action> {
    let mut actions = Vec::new();
    let windows = cfg!(windows);
    let shown: Vec<&vnp_core::scripts::Task> = vnp_core::scripts::TASKS
        .iter()
        .filter(|task| task.hosts_allows(windows))
        .collect();
    let native_count = shown.iter().filter(|task| task.native.is_some()).count();
    let script_count = shown.len() - native_count;
    widgets::footnote(
        ui,
        &format!(
            "{native_count} tarefas correm dentro da janela, sem script; {script_count} \
             resolvem para um ficheiro dentro de scripts/ ou dotfiles/. Não há caminhos \
             arbitrários nem strings de shell."
        ),
    );
    ui.add_space(10.0);
    let mut groups: Vec<&'static str> = Vec::new();
    for task in &shown {
        if !groups.contains(&task.group) {
            groups.push(task.group);
        }
    }
    for group in groups {
        widgets::section(ui, group, None, None);
        for task in shown.iter().filter(|task| task.group == group) {
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(task.label)
                                .size(theme::BODY)
                                .strong()
                                .color(theme::palette(ui.ctx()).text),
                        );
                        match task.native {
                            Some(native) => widgets::caption(ui, native.description()),
                            None => {
                                let path = vnp_core::scripts::resolve(task.script)
                                    .and_then(|spec| spec.path_for(windows))
                                    .unwrap_or("—");
                                widgets::path(ui, path);
                            }
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::primary_button(ui, "Executar").clicked() {
                            match task.native {
                                Some(native) => actions.push(Action::RunNative(native)),
                                None => {
                                    if task.confirm {
                                        window.confirm = Some(Confirm::Task(task.script.to_owned()));
                                    } else {
                                        actions.push(Action::RunTask(task.script.to_owned()));
                                    }
                                }
                            }
                        }
                        if let Some((text, tone)) = native_status(task.native, world) {
                            widgets::pill(ui, &text, tone);
                        }
                        match task.native {
                            Some(_) => widgets::badge(ui, "nativo", Tone::Slate),
                            None => widgets::badge(ui, task.script, Tone::Slate),
                        };
                    });
                });
                if let Some(native) = task.native {
                    native_result(ui, native, world);
                }
            });
            ui.add_space(6.0);
        }
        ui.add_space(8.0);
    }
    actions
}

/// The state a native launch is already in, before it is run.
fn native_status(native: Option<vnp_core::scripts::NativeTask>, world: &World) -> Option<(String, Tone)> {
    use vnp_core::scripts::NativeTask;
    match native? {
        NativeTask::OllamaCheck | NativeTask::OllamaOpen => match &world.ai.status {
            AiStatus::Ready { models, .. } => {
                Some((format!("ligado · {} modelo(s)", models.len()), Tone::Ok))
            }
            AiStatus::Off { .. } => Some(("não responde".to_owned(), Tone::Danger)),
            AiStatus::Unknown => None,
        },
        NativeTask::DockerOpen => Some(match &world.docker {
            DockerState::Up { .. } => ("a responder".to_owned(), Tone::Ok),
            DockerState::Denied { .. } => ("acesso recusado".to_owned(), Tone::Warn),
            DockerState::Down { .. } => ("não responde".to_owned(), Tone::Danger),
            DockerState::Unknown => return None,
        }),
        NativeTask::Dependencies | NativeTask::Peripherals => None,
    }
}

/// What a check found, drawn inside its own row.
fn native_result(ui: &mut Ui, native: vnp_core::scripts::NativeTask, world: &World) {
    use vnp_core::scripts::NativeTask;
    match native {
        NativeTask::Dependencies => {
            let Some(found) = &world.dependencies else {
                return;
            };
            ui.add_space(8.0);
            let columns = [
                Column::new("Programa"),
                Column::new("Versão").optional(),
                Column::at("Estado", 100.0),
            ];
            widgets::table(
                ui,
                &columns,
                found,
                |_| false,
                |cells, dependency| {
                    cells.strong(dependency.program);
                    cells.muted(&dependency.version);
                    cells.custom(|ui| {
                        if dependency.present {
                            widgets::pill(ui, "ok", Tone::Ok);
                        } else if dependency.required {
                            widgets::pill(ui, "em falta", Tone::Danger);
                        } else {
                            widgets::pill(ui, "opcional", Tone::Slate);
                        }
                    });
                },
            );
        }
        NativeTask::Peripherals => {
            let Some(devices) = &world.peripherals else {
                return;
            };
            ui.add_space(8.0);
            if devices.is_empty() {
                widgets::caption(ui, "Nenhum periférico ligado.");
                return;
            }
            for (kind, names) in vnp_core::peripherals::grouped(devices) {
                fact(ui, kind.label(), &names.join(" · "));
            }
        }
        NativeTask::OllamaCheck | NativeTask::OllamaOpen | NativeTask::DockerOpen => {}
    }
}

trait TaskHosts {
    fn hosts_allows(&self, windows: bool) -> bool;
}

impl TaskHosts for vnp_core::scripts::Task {
    fn hosts_allows(&self, windows: bool) -> bool {
        match self.hosts {
            vnp_core::scripts::Hosts::Any => true,
            vnp_core::scripts::Hosts::Windows => windows,
            vnp_core::scripts::Hosts::Unix => !windows,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vnp_core::net::{Adapter, Connectivity, DnsAnswer, Probe, Verdict};

    fn report() -> Connectivity {
        Connectivity {
            adapters: vec![Adapter {
                name: "Ethernet".to_owned(),
                address: Some("192.168.1.92".to_owned()),
            }],
            dns: Some(DnsAnswer {
                host: "www.microsoft.com".to_owned(),
                addresses: vec!["20.76.201.171".to_owned(), "20.76.201.172".to_owned()],
                milliseconds: 12,
            }),
            probes: vec![
                Probe {
                    target: "1.1.1.1:443".to_owned(),
                    ok: true,
                    milliseconds: 18,
                },
                Probe {
                    target: "8.8.8.8:53".to_owned(),
                    ok: false,
                    milliseconds: 1500,
                },
            ],
            received: 1_500_000,
            transmitted: 300_000,
        }
    }

    #[test]
    fn the_facts_name_what_answered_and_what_did_not() {
        let report = report();
        assert_eq!(adapters_summary(&report), "Ethernet · 192.168.1.92");
        assert_eq!(reach_summary(&report), "1.1.1.1:443 respondeu em 18 ms");
        assert_eq!(dns_summary(&report), "www.microsoft.com → 2 endereço(s) em 12 ms");
        assert!(traffic_summary(&report).contains("recebidos"));
        assert!(traffic_summary(&report).contains("enviados desde o arranque"));
    }

    #[test]
    fn a_silent_network_says_so_instead_of_showing_zero() {
        let report = Connectivity::default();
        assert_eq!(adapters_summary(&report), "nenhum com endereço");
        assert!(reach_summary(&report).contains("nada respondeu"));
        assert_eq!(dns_summary(&report), "nenhum nome resolveu");
    }

    #[test]
    fn every_verdict_has_a_pill_with_a_meaning() {
        assert_eq!(verdict_pill(Verdict::Online), ("ligado", Tone::Ok));
        assert_eq!(verdict_pill(Verdict::DnsOnly), ("só nomes", Tone::Warn));
        assert_eq!(verdict_pill(Verdict::ReachOnly), ("sem nomes", Tone::Warn));
        assert_eq!(verdict_pill(Verdict::Offline), ("sem ligação", Tone::Danger));
    }

    #[test]
    fn the_native_rows_show_the_state_they_are_already_in() {
        use vnp_core::scripts::NativeTask;
        let mut world = World::default();
        assert!(native_status(None, &world).is_none());
        assert!(native_status(Some(NativeTask::Dependencies), &world).is_none());
        assert!(native_status(Some(NativeTask::DockerOpen), &world).is_none());

        world.docker = DockerState::Up {
            containers: Vec::new(),
            images: 0,
            disk: None,
        };
        assert_eq!(
            native_status(Some(NativeTask::DockerOpen), &world),
            Some(("a responder".to_owned(), Tone::Ok))
        );
        world.docker = DockerState::Denied {
            reason: "pipe".to_owned(),
        };
        assert_eq!(
            native_status(Some(NativeTask::DockerOpen), &world),
            Some(("acesso recusado".to_owned(), Tone::Warn))
        );

        world.ai.status = AiStatus::Ready {
            host: "http://127.0.0.1:11434".to_owned(),
            models: Vec::new(),
        };
        assert_eq!(
            native_status(Some(NativeTask::OllamaCheck), &world),
            Some(("ligado · 0 modelo(s)".to_owned(), Tone::Ok))
        );
        world.ai.status = AiStatus::Off {
            reason: "off".to_owned(),
        };
        assert_eq!(
            native_status(Some(NativeTask::OllamaOpen), &world),
            Some(("não responde".to_owned(), Tone::Danger))
        );
    }
}
