use crate::model::{
    format_bytes, AnalysisResult, AppSettings, Category, DriveInfo, HistoryEntry, OrgReport,
    ScanMode,
};
use crate::ops::{
    app_data_dir, check_for_updates, execute_organization, load_history, load_settings, open_url,
    reveal_in_explorer, save_history, save_settings, undo_last_entry, OrgEvent, UpdateStatus,
};
use crate::scanner::{list_available_drives, run_scan, ScanEvent};
use eframe::egui::{self, Color32, RichText, Rounding, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const BG_DARK: Color32 = Color32::from_rgb(19, 23, 32);
const BG_SIDEBAR: Color32 = Color32::from_rgb(14, 17, 24);
const BG_CARD: Color32 = Color32::from_rgb(26, 32, 44);
const BG_CARD_ALT: Color32 = Color32::from_rgb(33, 40, 54);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(46, 55, 72);
const GOLD: Color32 = Color32::from_rgb(217, 164, 65);
const TEAL: Color32 = Color32::from_rgb(56, 178, 172);
const GREEN: Color32 = Color32::from_rgb(99, 185, 149);
const RED: Color32 = Color32::from_rgb(224, 108, 117);
const TEXT_MAIN: Color32 = Color32::from_rgb(232, 236, 243);
const TEXT_MUTED: Color32 = Color32::from_rgb(142, 152, 170);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Analyse,
    Suggestions,
    Organisation,
    Historique,
    Parametres,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SuggSubTab {
    Isolated,
    OldDownloads,
    Projects,
    Merges,
}

pub struct OrdoDiskApp {
    tab: NavTab,
    sugg_tab: SuggSubTab,
    logo_tex: Option<egui::TextureHandle>,

    drives: Vec<DriveInfo>,
    selected_drive_idx: usize,
    scan_mode: ScanMode,
    custom_folder: Option<PathBuf>,

    settings: AppSettings,
    new_excluded_input: String,
    history: Vec<HistoryEntry>,

    scanning: bool,
    scan_current_path: String,
    scan_files_count: usize,
    scan_cancel: Arc<AtomicBool>,
    scan_rx: Option<Receiver<ScanEvent>>,
    analysis: Option<AnalysisResult>,

    sugg_search: String,
    sugg_cat_filter: Option<Category>,

    organizing: bool,
    org_progress_label: String,
    org_progress_cur: usize,
    org_progress_tot: usize,
    org_cancel: Arc<AtomicBool>,
    org_rx: Option<Receiver<OrgEvent>>,
    org_report: Option<OrgReport>,

    status_banner: Option<(String, bool)>,
    splash_start: Option<Instant>,

    update_checking: bool,
    update_rx: Option<Receiver<UpdateStatus>>,
    update_status: Option<UpdateStatus>,
}

impl OrdoDiskApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_theme(&cc.egui_ctx);
        let logo_tex = load_logo_texture(&cc.egui_ctx);
        let drives = list_available_drives();
        let settings = load_settings();
        let history = load_history();

        Self {
            tab: NavTab::Analyse,
            sugg_tab: SuggSubTab::Isolated,
            logo_tex,
            drives,
            selected_drive_idx: 0,
            scan_mode: ScanMode::Prudent,
            custom_folder: None,
            settings,
            new_excluded_input: String::new(),
            history,
            scanning: false,
            scan_current_path: String::new(),
            scan_files_count: 0,
            scan_cancel: Arc::new(AtomicBool::new(false)),
            scan_rx: None,
            analysis: None,
            sugg_search: String::new(),
            sugg_cat_filter: None,
            organizing: false,
            org_progress_label: String::new(),
            org_progress_cur: 0,
            org_progress_tot: 0,
            org_cancel: Arc::new(AtomicBool::new(false)),
            org_rx: None,
            org_report: None,
            status_banner: None,
            splash_start: Some(Instant::now()),
            update_checking: false,
            update_rx: None,
            update_status: None,
        }
    }

    fn start_scan(&mut self) {
        if self.scanning {
            return;
        }
        let (root_path, root_label) = if self.scan_mode == ScanMode::CustomFolder {
            let Some(folder) = self.custom_folder.clone() else {
                self.status_banner = Some((
                    "Choisis d'abord un dossier personnalisé à analyser.".to_string(),
                    true,
                ));
                return;
            };
            let lbl = folder.to_string_lossy().to_string();
            (folder, lbl)
        } else {
            let drv = self.drives.get(self.selected_drive_idx);
            let letter = drv.map(|d| d.letter.clone()).unwrap_or_else(|| "C:".to_string());
            let lbl = drv.map(|d| d.display_name()).unwrap_or_else(|| letter.clone());
            (PathBuf::from(format!("{}\\", letter)), lbl)
        };

        self.scanning = true;
        self.scan_current_path = root_label.clone();
        self.scan_files_count = 0;
        self.org_report = None;
        self.status_banner = None;

        let cancel = Arc::new(AtomicBool::new(false));
        self.scan_cancel = cancel.clone();
        let (tx, rx) = mpsc::channel();
        self.scan_rx = Some(rx);

        let settings = self.settings.clone();
        let mode = self.scan_mode;
        thread::spawn(move || {
            run_scan(root_path, root_label, mode, settings, cancel, tx);
        });
    }

    fn start_organization(&mut self) {
        if self.organizing {
            return;
        }
        let Some(res) = &self.analysis else {
            return;
        };
        let files: Vec<_> = res
            .isolated_files
            .iter()
            .filter(|s| s.selected)
            .cloned()
            .collect();
        let downloads: Vec<_> = res
            .old_downloads
            .iter()
            .filter(|s| s.selected)
            .cloned()
            .collect();
        let projects: Vec<_> = res
            .project_suggestions
            .iter()
            .filter(|s| s.selected)
            .cloned()
            .collect();
        let merges: Vec<_> = res
            .folder_merges
            .iter()
            .filter(|s| s.selected)
            .cloned()
            .collect();

        if files.is_empty() && downloads.is_empty() && projects.is_empty() && merges.is_empty() {
            self.status_banner = Some(("Aucun élément sélectionné à organiser.".to_string(), true));
            return;
        }

        self.organizing = true;
        self.org_progress_cur = 0;
        self.org_progress_tot = files.len() + downloads.len() + projects.len() + merges.len();
        self.org_progress_label = "Préparation...".to_string();
        self.org_report = None;

        let cancel = Arc::new(AtomicBool::new(false));
        self.org_cancel = cancel.clone();
        let (tx, rx) = mpsc::channel();
        self.org_rx = Some(rx);
        let excluded = self.settings.custom_excluded_dirs.clone();

        thread::spawn(move || {
            execute_organization(files, downloads, projects, merges, excluded, cancel, tx);
        });
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.scan_rx {
            let mut done = false;
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    ScanEvent::Progress(path, count) => {
                        self.scan_current_path = path;
                        self.scan_files_count = count;
                    }
                    ScanEvent::Finished(result) => {
                        self.analysis = Some(result);
                        self.scanning = false;
                        done = true;
                        self.status_banner = Some(("Analyse terminée avec succès.".to_string(), false));
                    }
                    ScanEvent::Cancelled => {
                        self.scanning = false;
                        done = true;
                        self.status_banner = Some(("Analyse annulée.".to_string(), true));
                    }
                }
            }
            if done {
                self.scan_rx = None;
            } else {
                ctx.request_repaint();
            }
        }

        if let Some(rx) = &self.org_rx {
            let mut done = false;
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    OrgEvent::Progress(label, cur, tot) => {
                        self.org_progress_label = label;
                        self.org_progress_cur = cur;
                        self.org_progress_tot = tot;
                    }
                    OrgEvent::Finished(report, new_entries) => {
                        self.history.extend(new_entries);
                        save_history(&self.history);
                        self.org_report = Some(report);
                        self.organizing = false;
                        done = true;
                        self.status_banner = Some((
                            "Organisation terminée. Consultez le rapport ou l'historique.".to_string(),
                            false,
                        ));
                    }
                }
            }
            if done {
                self.org_rx = None;
            } else {
                ctx.request_repaint();
            }
        }
        if let Some(rx) = &self.update_rx {
            if let Ok(st) = rx.try_recv() {
                self.update_status = Some(st);
                self.update_checking = false;
                self.update_rx = None;
            } else {
                ctx.request_repaint();
            }
        }
    }
}

impl eframe::App for OrdoDiskApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background(ctx);

        if let Some(started) = self.splash_start {
            let splash_duration = Duration::from_millis(2600);
            let elapsed = started.elapsed();
            if elapsed < splash_duration {
                let progress = (elapsed.as_secs_f32() / splash_duration.as_secs_f32()).clamp(0.0, 1.0);
                egui::CentralPanel::default()
                    .frame(egui::Frame::none().fill(BG_DARK))
                    .show(ctx, |ui| {
                        let avail = ui.available_size();
                        ui.allocate_ui_with_layout(
                            avail,
                            egui::Layout::centered_and_justified(egui::Direction::TopDown),
                            |ui| {
                                ui.vertical_centered(|ui| {
                                    ui.add_space((avail.y * 0.22).max(40.0));
                                    if let Some(tex) = &self.logo_tex {
                                        ui.add(
                                            egui::Image::new(tex)
                                                .fit_to_exact_size(Vec2::splat(148.0))
                                                .rounding(24.0),
                                        );
                                    }
                                    ui.add_space(20.0);
                                    ui.label(
                                        RichText::new("OrdoDisk")
                                            .size(38.0)
                                            .strong()
                                            .color(GOLD),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new("Organisateur intelligent de disque")
                                            .size(15.0)
                                            .color(TEXT_MUTED),
                                    );
                                    ui.add_space(28.0);
                                    ui.add(
                                        egui::ProgressBar::new(progress)
                                            .desired_width(280.0)
                                            .desired_height(6.0)
                                            .fill(TEAL),
                                    );
                                    ui.add_space(10.0);
                                    ui.label(
                                        RichText::new("Chargement de l'espace de travail...")
                                            .size(11.5)
                                            .color(TEXT_MUTED),
                                    );
                                });
                            },
                        );
                    });
                ctx.request_repaint();
                return;
            } else {
                self.splash_start = None;
            }
        }

        egui::SidePanel::left("sidebar")
            .exact_width(228.0)
            .frame(egui::Frame::none().fill(BG_SIDEBAR).inner_margin(16.0))
            .show(ctx, |ui| {
                self.draw_sidebar(ui);
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG_DARK).inner_margin(24.0))
            .show(ctx, |ui| {
                if let Some((msg, is_err)) = &self.status_banner.clone() {
                    let bg = if *is_err {
                        Color32::from_rgb(64, 28, 34)
                    } else {
                        Color32::from_rgb(24, 52, 46)
                    };
                    let fg = if *is_err { RED } else { GREEN };
                    egui::Frame::none()
                        .fill(bg)
                        .stroke(Stroke::new(1.0, fg))
                        .rounding(8.0)
                        .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(msg).color(fg).strong());
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("Fermer").clicked() {
                                            self.status_banner = None;
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(10.0);
                }

                match self.tab {
                    NavTab::Analyse => self.draw_analyse_tab(ui),
                    NavTab::Suggestions => self.draw_suggestions_tab(ui),
                    NavTab::Organisation => self.draw_organisation_tab(ui),
                    NavTab::Historique => self.draw_historique_tab(ui),
                    NavTab::Parametres => self.draw_parametres_tab(ui),
                }
            });
    }
}

impl OrdoDiskApp {
    fn draw_sidebar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(tex) = &self.logo_tex {
                ui.add(egui::Image::new(tex).fit_to_exact_size(Vec2::splat(42.0)).rounding(8.0));
            }
            ui.vertical(|ui| {
                ui.label(RichText::new("OrdoDisk").size(20.0).strong().color(GOLD));
                ui.label(RichText::new("Organisateur v2.0").size(11.0).color(TEXT_MUTED));
            });
        });

        ui.add_space(22.0);
        ui.separator();
        ui.add_space(12.0);

        let sugg_count = self
            .analysis
            .as_ref()
            .map(|a| {
                a.isolated_files.len()
                    + a.old_downloads.len()
                    + a.project_suggestions.len()
                    + a.folder_merges.len()
            })
            .unwrap_or(0);

        self.nav_button(ui, NavTab::Analyse, "Analyse du disque", None);
        self.nav_button(
            ui,
            NavTab::Suggestions,
            "Suggestions",
            if sugg_count > 0 { Some(sugg_count) } else { None },
        );
        self.nav_button(ui, NavTab::Organisation, "Organisation", None);
        self.nav_button(
            ui,
            NavTab::Historique,
            "Historique",
            if !self.history.is_empty() {
                Some(self.history.len())
            } else {
                None
            },
        );
        self.nav_button(ui, NavTab::Parametres, "Paramètres", None);

        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.label(
                RichText::new("100% hors ligne • Rust natif")
                    .size(10.5)
                    .color(TEXT_MUTED),
            );
            if let Some(res) = &self.analysis {
                ui.add_space(6.0);
                egui::Frame::none()
                    .fill(BG_CARD)
                    .rounding(8.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("Score : {}/100", res.score.total))
                                .color(score_color(res.score.total))
                                .strong(),
                        );
                        ui.label(
                            RichText::new(format!("{} fichiers scannés", res.total_files_scanned))
                                .size(11.0)
                                .color(TEXT_MUTED),
                        );
                    });
            }
        });
    }

    fn nav_button(&mut self, ui: &mut egui::Ui, target: NavTab, label: &str, badge: Option<usize>) {
        let active = self.tab == target;
        let fill = if active { BG_CARD_ALT } else { Color32::TRANSPARENT };
        let stroke = if active {
            Stroke::new(1.0, GOLD)
        } else {
            Stroke::NONE
        };
        let text_color = if active { GOLD } else { TEXT_MAIN };

        let resp = egui::Frame::none()
            .fill(fill)
            .stroke(stroke)
            .rounding(8.0)
            .inner_margin(egui::Margin::symmetric(12.0, 9.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).color(text_color).size(13.5).strong());
                    if let Some(cnt) = badge {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::Frame::none()
                                .fill(Color32::from_rgb(45, 55, 75))
                                .rounding(10.0)
                                .inner_margin(egui::Margin::symmetric(7.0, 2.0))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(cnt.to_string()).size(11.0).color(TEAL));
                                });
                        });
                    }
                });
            })
            .response
            .interact(egui::Sense::click());

        if resp.clicked() {
            self.tab = target;
        }
        ui.add_space(5.0);
    }

    fn draw_analyse_tab(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Analyse du disque").size(24.0).strong().color(TEXT_MAIN));
        ui.label(
            RichText::new(
                "Analysez vos disques en lecture seule, obtenez votre score d'organisation et classez vos fichiers en toute sécurité.",
            )
            .color(TEXT_MUTED),
        );
        ui.add_space(14.0);

        // Barre de contrôle
        card_frame().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Source :").strong());
                if self.scan_mode != ScanMode::CustomFolder {
                    let current_lbl = self
                        .drives
                        .get(self.selected_drive_idx)
                        .map(|d| d.display_name())
                        .unwrap_or_else(|| "C: (Disque local)".to_string());
                    egui::ComboBox::from_id_salt("drive_select")
                        .selected_text(&current_lbl)
                        .width(210.0)
                        .show_ui(ui, |ui| {
                            for (i, d) in self.drives.iter().enumerate() {
                                let txt = format!(
                                    "{} — {} libres / {}",
                                    d.display_name(),
                                    format_bytes(d.free_bytes),
                                    format_bytes(d.total_bytes)
                                );
                                ui.selectable_value(&mut self.selected_drive_idx, i, txt);
                            }
                        });
                    if ui.small_button("Actualiser").clicked() {
                        self.drives = list_available_drives();
                        if self.selected_drive_idx >= self.drives.len() {
                            self.selected_drive_idx = 0;
                        }
                    }
                } else {
                    let folder_lbl = self
                        .custom_folder
                        .as_ref()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|| "Aucun dossier choisi".to_string());
                    ui.label(RichText::new(folder_lbl).color(TEAL));
                    if ui.button("Choisir un dossier...").clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            self.custom_folder = Some(dir);
                        }
                    }
                }

                ui.add_space(12.0);
                ui.label(RichText::new("Mode :").strong());
                ui.radio_value(&mut self.scan_mode, ScanMode::Prudent, "Prudent");
                ui.radio_value(&mut self.scan_mode, ScanMode::Complet, "Complet");
                ui.radio_value(&mut self.scan_mode, ScanMode::CustomFolder, "Dossier");

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.scanning {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Annuler").color(Color32::WHITE))
                                    .fill(RED),
                            )
                            .clicked()
                        {
                            self.scan_cancel.store(true, Ordering::Relaxed);
                        }
                    } else if ui
                        .add(
                            egui::Button::new(
                                RichText::new("  Lancer l'analyse  ").color(BG_DARK).strong(),
                            )
                            .fill(GOLD)
                            .min_size(Vec2::new(150.0, 34.0)),
                        )
                        .clicked()
                    {
                        self.start_scan();
                    }
                });
            });

            if let Some(drv) = self.drives.get(self.selected_drive_idx) {
                if self.scan_mode != ScanMode::CustomFolder && drv.total_bytes > 0 {
                    ui.add_space(8.0);
                    let used = drv.total_bytes.saturating_sub(drv.free_bytes);
                    let ratio = (used as f32 / drv.total_bytes as f32).clamp(0.0, 1.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Espace {} : {} utilisés / {} ({} libres)",
                                drv.display_name(),
                                format_bytes(used),
                                format_bytes(drv.total_bytes),
                                format_bytes(drv.free_bytes)
                            ))
                            .size(11.5)
                            .color(TEXT_MUTED),
                        );
                    });
                    ui.add(
                        egui::ProgressBar::new(ratio)
                            .desired_height(6.0)
                            .fill(TEAL),
                    );
                }
            }
        });

        ui.add_space(14.0);

        if self.scanning {
            card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new(format!(
                            "Analyse en cours... ({} fichiers lus)",
                            self.scan_files_count
                        ))
                        .strong()
                        .color(GOLD),
                    );
                });
                ui.label(
                    RichText::new(&self.scan_current_path)
                        .size(11.5)
                        .color(TEXT_MUTED),
                );
            });
            return;
        }

        let Some(res) = self.analysis.clone() else {
            card_frame().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(28.0);
                    ui.label(
                        RichText::new("Prêt pour l'analyse")
                            .size(18.0)
                            .strong()
                            .color(TEXT_MAIN),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Le mode Prudent inspecte Bureau, Téléchargements, Documents et la racine.\nLes dossiers système, jeux et logiciels sont automatiquement protégés.",
                        )
                        .color(TEXT_MUTED),
                    );
                    ui.add_space(28.0);
                });
            });
            return;
        };

        // Résultats : Score + Résumé
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.columns(2, |cols| {
                // Colonne gauche : Score
                card_frame().show(&mut cols[0], |ui| {
                    let clr = score_color(res.score.total);
                    ui.label(RichText::new("Score d'organisation").size(15.0).strong());
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{}/100", res.score.total))
                                .size(38.0)
                                .strong()
                                .color(clr),
                        );
                        ui.vertical(|ui| {
                            ui.add_space(8.0);
                            ui.label(RichText::new(&res.score.label).size(16.0).strong().color(clr));
                            ui.label(
                                RichText::new(format!("Analyse en {:.2} s", res.duration_secs))
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                        });
                    });
                    ui.add(
                        egui::ProgressBar::new(res.score.total as f32 / 100.0)
                            .desired_height(8.0)
                            .fill(clr),
                    );
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(format!(
                            "Pénalités : Isolés -{} | Bureau -{} | Projets -{} | Téléchargements -{} | Doublons -{}",
                            res.score.isolated_penalty,
                            res.score.desktop_penalty,
                            res.score.project_penalty,
                            res.score.download_penalty,
                            res.score.merge_penalty
                        ))
                        .size(11.5)
                        .color(TEXT_MUTED),
                    );
                });

                // Colonne droite : Volume & Protections
                card_frame().show(&mut cols[1], |ui| {
                    ui.label(RichText::new("Résumé du scan").size(15.0).strong());
                    ui.add_space(8.0);
                    ui.label(format!(
                        "• Fichiers analysés : {} ({})",
                        res.total_files_scanned,
                        format_bytes(res.total_bytes_scanned)
                    ));
                    ui.label(format!("• Dossiers parcourus : {}", res.total_dirs_scanned));
                    ui.label(
                        RichText::new(format!(
                            "• Dossiers/fichiers protégés ignorés : {}",
                            res.protected_skipped
                        ))
                        .color(TEAL),
                    );
                    ui.add_space(8.0);
                    let total_sugg = res.isolated_files.len()
                        + res.old_downloads.len()
                        + res.project_suggestions.len()
                        + res.folder_merges.len();
                    ui.horizontal(|ui| {
                        if ui
                            .button(format!("Voir les {} suggestions", total_sugg))
                            .clicked()
                        {
                            self.tab = NavTab::Suggestions;
                        }
                        if total_sugg > 0
                            && ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Organiser maintenant").color(BG_DARK).strong(),
                                    )
                                    .fill(TEAL),
                                )
                                .clicked()
                        {
                            self.tab = NavTab::Organisation;
                        }
                    });
                });
            });

            ui.add_space(14.0);
            ui.label(RichText::new("Répartition par catégorie").size(16.0).strong());
            ui.add_space(8.0);

            ui.horizontal_wrapped(|ui| {
                for cat in Category::ALL {
                    let stat = res.category_stats.get(&cat).cloned().unwrap_or_default();
                    egui::Frame::none()
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                        .rounding(8.0)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            ui.set_min_width(142.0);
                            ui.label(
                                RichText::new(format!("{} {}", cat.badge(), cat.label()))
                                    .strong()
                                    .color(GOLD),
                            );
                            ui.label(RichText::new(format!("{} fichiers", stat.count)).size(13.0));
                            ui.label(
                                RichText::new(format_bytes(stat.total_bytes))
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                        });
                }
            });
        });
    }

    fn draw_suggestions_tab(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Suggestions de rangement").size(24.0).strong());
        ui.label(
            RichText::new("Cochez ou décochez les éléments avant de lancer l'organisation.")
                .color(TEXT_MUTED),
        );
        ui.add_space(12.0);

        let Some(res) = &mut self.analysis else {
            card_frame().show(ui, |ui| {
                ui.label("Lancez d'abord une analyse dans l'onglet « Analyse du disque ».");
            });
            return;
        };

        // Sous-onglets + barre d'outils
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(
                &mut self.sugg_tab,
                SuggSubTab::Isolated,
                format!("Fichiers isolés ({})", res.isolated_files.len()),
            );
            ui.selectable_value(
                &mut self.sugg_tab,
                SuggSubTab::OldDownloads,
                format!("Téléchargements anciens ({})", res.old_downloads.len()),
            );
            ui.selectable_value(
                &mut self.sugg_tab,
                SuggSubTab::Projects,
                format!("Projets détectés ({})", res.project_suggestions.len()),
            );
            ui.selectable_value(
                &mut self.sugg_tab,
                SuggSubTab::Merges,
                format!("Dossiers à fusionner ({})", res.folder_merges.len()),
            );
        });

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Filtre :");
            ui.add(
                egui::TextEdit::singleline(&mut self.sugg_search)
                    .hint_text("Rechercher un nom...")
                    .desired_width(210.0),
            );
            if matches!(self.sugg_tab, SuggSubTab::Isolated | SuggSubTab::OldDownloads) {
                let cat_lbl = self
                    .sugg_cat_filter
                    .map(|c| c.label().to_string())
                    .unwrap_or_else(|| "Toutes catégories".to_string());
                egui::ComboBox::from_id_salt("sugg_cat")
                    .selected_text(cat_lbl)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.sugg_cat_filter, None, "Toutes catégories");
                        for cat in Category::ALL {
                            ui.selectable_value(&mut self.sugg_cat_filter, Some(cat), cat.label());
                        }
                    });
            }

            if ui.button("Tout cocher").clicked() {
                match self.sugg_tab {
                    SuggSubTab::Isolated => res.isolated_files.iter_mut().for_each(|s| s.selected = true),
                    SuggSubTab::OldDownloads => res.old_downloads.iter_mut().for_each(|s| s.selected = true),
                    SuggSubTab::Projects => res.project_suggestions.iter_mut().for_each(|s| s.selected = true),
                    SuggSubTab::Merges => res.folder_merges.iter_mut().for_each(|s| s.selected = true),
                }
            }
            if ui.button("Tout décocher").clicked() {
                match self.sugg_tab {
                    SuggSubTab::Isolated => res.isolated_files.iter_mut().for_each(|s| s.selected = false),
                    SuggSubTab::OldDownloads => res.old_downloads.iter_mut().for_each(|s| s.selected = false),
                    SuggSubTab::Projects => res.project_suggestions.iter_mut().for_each(|s| s.selected = false),
                    SuggSubTab::Merges => res.folder_merges.iter_mut().for_each(|s| s.selected = false),
                }
            }
        });

        ui.add_space(10.0);
        let q = self.sugg_search.to_lowercase();

        egui::ScrollArea::vertical().show(ui, |ui| {
            match self.sugg_tab {
                SuggSubTab::Isolated => {
                    draw_file_suggestion_list(ui, &mut res.isolated_files, &q, self.sugg_cat_filter);
                }
                SuggSubTab::OldDownloads => {
                    draw_file_suggestion_list(ui, &mut res.old_downloads, &q, self.sugg_cat_filter);
                }
                SuggSubTab::Projects => {
                    if res.project_suggestions.is_empty() {
                        ui.label(RichText::new("Aucun projet détecté.").color(TEXT_MUTED));
                    }
                    for p in &mut res.project_suggestions {
                        if !q.is_empty() && !p.name.to_lowercase().contains(&q) {
                            continue;
                        }
                        card_frame().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut p.selected, "");
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(format!("{} ({})", p.name, p.project_type))
                                            .strong()
                                            .color(GOLD),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} -> {}",
                                            p.source.display(),
                                            p.destination.display()
                                        ))
                                        .size(11.5)
                                        .color(TEXT_MUTED),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} fichiers • {}",
                                            p.file_count,
                                            format_bytes(p.total_bytes)
                                        ))
                                        .size(11.0)
                                        .color(TEAL),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("Ouvrir").clicked() {
                                            reveal_in_explorer(&p.source);
                                        }
                                    },
                                );
                            });
                        });
                        ui.add_space(6.0);
                    }
                }
                SuggSubTab::Merges => {
                    if res.folder_merges.is_empty() {
                        ui.label(RichText::new("Aucun dossier en doublon détecté.").color(TEXT_MUTED));
                    }
                    for m in &mut res.folder_merges {
                        if !q.is_empty()
                            && !m.source.to_string_lossy().to_lowercase().contains(&q)
                        {
                            continue;
                        }
                        card_frame().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut m.selected, "");
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(format!("Fusionner vers « {} »", m.canonical_name))
                                            .strong()
                                            .color(GOLD),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} -> {}",
                                            m.source.display(),
                                            m.target.display()
                                        ))
                                        .size(11.5)
                                        .color(TEXT_MUTED),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} fichiers • {}",
                                            m.file_count,
                                            format_bytes(m.total_bytes)
                                        ))
                                        .size(11.0)
                                        .color(TEAL),
                                    );
                                });
                            });
                        });
                        ui.add_space(6.0);
                    }
                }
            }
        });
    }

    fn draw_organisation_tab(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Organisation").size(24.0).strong());
        ui.label(
            RichText::new(
                "Exécute les déplacements sélectionnés avec vérification de taille et historique annulable.",
            )
            .color(TEXT_MUTED),
        );
        ui.add_space(14.0);

        let Some(res) = &self.analysis else {
            card_frame().show(ui, |ui| {
                ui.label("Lancez d'abord une analyse pour préparer le rangement.");
            });
            return;
        };

        let n_files = res.isolated_files.iter().filter(|s| s.selected).count();
        let n_dl = res.old_downloads.iter().filter(|s| s.selected).count();
        let n_proj = res.project_suggestions.iter().filter(|s| s.selected).count();
        let n_merge = res.folder_merges.iter().filter(|s| s.selected).count();
        let total = n_files + n_dl + n_proj + n_merge;

        card_frame().show(ui, |ui| {
            ui.label(RichText::new("Récapitulatif de la sélection").size(16.0).strong());
            ui.add_space(8.0);
            ui.label(format!("• Fichiers isolés sélectionnés : {}", n_files));
            ui.label(format!("• Téléchargements anciens sélectionnés : {}", n_dl));
            ui.label(format!("• Projets sélectionnés : {}", n_proj));
            ui.label(format!("• Fusions de dossiers sélectionnées : {}", n_merge));
            ui.add_space(12.0);

            if self.organizing {
                let ratio = if self.org_progress_tot > 0 {
                    self.org_progress_cur as f32 / self.org_progress_tot as f32
                } else {
                    0.0
                };
                ui.add(
                    egui::ProgressBar::new(ratio)
                        .text(format!(
                            "{} / {}",
                            self.org_progress_cur, self.org_progress_tot
                        ))
                        .fill(TEAL),
                );
                ui.label(
                    RichText::new(&self.org_progress_label)
                        .size(11.5)
                        .color(TEXT_MUTED),
                );
                if ui.button("Interrompre").clicked() {
                    self.org_cancel.store(true, Ordering::Relaxed);
                }
            } else {
                ui.add_enabled_ui(total > 0, |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("  Lancer le rangement ({} éléments)  ", total))
                                    .color(BG_DARK)
                                    .strong(),
                            )
                            .fill(GOLD)
                            .min_size(Vec2::new(240.0, 38.0)),
                        )
                        .clicked()
                    {
                        self.start_organization();
                    }
                });
            }
        });

        if let Some(rep) = &self.org_report {
            ui.add_space(14.0);
            card_frame().show(ui, |ui| {
                ui.label(RichText::new("Rapport d'exécution").size(16.0).strong().color(GREEN));
                ui.add_space(6.0);
                ui.label(format!("• Fichiers déplacés : {}", rep.files_moved));
                ui.label(format!("• Téléchargements rangés : {}", rep.downloads_moved));
                ui.label(format!("• Projets déplacés : {}", rep.projects_moved));
                ui.label(format!("• Dossiers fusionnés : {}", rep.merges_done));
                ui.label(format!("• Volume déplacé : {}", format_bytes(rep.bytes_moved)));
                if rep.failed > 0 {
                    ui.label(RichText::new(format!("• Échecs : {}", rep.failed)).color(RED));
                    for err in rep.errors.iter().take(10) {
                        ui.label(RichText::new(format!("  - {}", err)).size(11.5).color(RED));
                    }
                }
            });
        }
    }

    fn draw_historique_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Historique des déplacements").size(24.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(!self.history.is_empty(), egui::Button::new("Vider l'historique"))
                    .clicked()
                {
                    self.history.clear();
                    save_history(&self.history);
                }
                if ui
                    .add_enabled(
                        !self.history.is_empty(),
                        egui::Button::new(
                            RichText::new("Annuler le dernier déplacement")
                                .color(BG_DARK)
                                .strong(),
                        )
                        .fill(GOLD),
                    )
                    .clicked()
                {
                    match undo_last_entry(&mut self.history) {
                        Ok(msg) => self.status_banner = Some((msg, false)),
                        Err(err) => self.status_banner = Some((err, true)),
                    }
                }
            });
        });

        ui.add_space(12.0);
        if self.history.is_empty() {
            card_frame().show(ui, |ui| {
                ui.label(RichText::new("Aucun déplacement enregistré.").color(TEXT_MUTED));
            });
            return;
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            for entry in self.history.iter().rev().take(300) {
                card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("[{}] {}", entry.kind, entry.category))
                                .strong()
                                .color(TEAL),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(&entry.date).size(11.0).color(TEXT_MUTED));
                        });
                    });
                    ui.label(
                        RichText::new(format!("De : {}", entry.source))
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );
                    ui.label(
                        RichText::new(format!("Vers : {}", entry.destination))
                            .size(11.5)
                            .color(TEXT_MAIN),
                    );
                });
                ui.add_space(5.0);
            }
        });
    }

    fn draw_parametres_tab(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Paramètres").size(24.0).strong());
        ui.add_space(12.0);

        let mut changed = false;
        card_frame().show(ui, |ui| {
            ui.label(RichText::new("Règles de tri").size(16.0).strong().color(GOLD));
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label("Âge minimum des téléchargements anciens (jours) :");
                if ui
                    .add(egui::DragValue::new(&mut self.settings.old_download_days).range(1..=365))
                    .changed()
                {
                    changed = true;
                }
            });

            if ui
                .checkbox(
                    &mut self.settings.use_subcategories,
                    "Classer en sous-catégories (Captures d'écran, Administratif, Clips...)",
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(
                    &mut self.settings.include_code_in_sort,
                    "Inclure les fichiers de code isolés dans le rangement automatique",
                )
                .changed()
            {
                changed = true;
            }

            ui.add_space(10.0);
            ui.label(RichText::new("Dossier de destination :").strong());
            let dest_lbl = self
                .settings
                .custom_target_root
                .clone()
                .unwrap_or_else(|| "Par défaut (%USERPROFILE%\\OrdoDisk_Sorted)".to_string());
            ui.horizontal(|ui| {
                ui.label(RichText::new(dest_lbl).color(TEAL));
                if ui.button("Choisir...").clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        self.settings.custom_target_root = Some(dir.to_string_lossy().to_string());
                        changed = true;
                    }
                }
                if self.settings.custom_target_root.is_some() && ui.button("Par défaut").clicked() {
                    self.settings.custom_target_root = None;
                    changed = true;
                }
            });
        });

        ui.add_space(12.0);
        card_frame().show(ui, |ui| {
            ui.label(
                RichText::new("Dossiers exclus supplémentaires")
                    .size(16.0)
                    .strong()
                    .color(GOLD),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_excluded_input)
                        .hint_text("Nom exact du dossier à ignorer...")
                        .desired_width(240.0),
                );
                if ui.button("Ajouter").clicked() {
                    let val = self.new_excluded_input.trim().to_string();
                    if !val.is_empty() && !self.settings.custom_excluded_dirs.contains(&val) {
                        self.settings.custom_excluded_dirs.push(val);
                        self.new_excluded_input.clear();
                        changed = true;
                    }
                }
            });
            ui.add_space(6.0);
            let mut remove_idx: Option<usize> = None;
            for (i, d) in self.settings.custom_excluded_dirs.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(format!("• {}", d));
                    if ui.small_button("Retirer").clicked() {
                        remove_idx = Some(i);
                    }
                });
            }
            if let Some(idx) = remove_idx {
                self.settings.custom_excluded_dirs.remove(idx);
                changed = true;
            }
        });

        ui.add_space(12.0);
        card_frame().show(ui, |ui| {
            ui.label(
                RichText::new("Mises à jour du logiciel")
                    .size(16.0)
                    .strong()
                    .color(GOLD),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("Version installée : v{}", env!("CARGO_PKG_VERSION")))
                    .color(TEXT_MAIN),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Source de mise à jour (URL JSON / GitHub Releases, optionnel) :");
            });
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.settings.update_manifest_url)
                        .hint_text("https://api.github.com/repos/.../releases/latest")
                        .desired_width(460.0),
                )
                .changed()
            {
                changed = true;
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if self.update_checking {
                    ui.spinner();
                    ui.label(RichText::new("Vérification en cours...").color(GOLD));
                } else if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Vérifier les mises à jour")
                                .color(BG_DARK)
                                .strong(),
                        )
                        .fill(TEAL),
                    )
                    .clicked()
                {
                    self.update_checking = true;
                    let (tx, rx) = mpsc::channel();
                    self.update_rx = Some(rx);
                    let url = self.settings.update_manifest_url.clone();
                    thread::spawn(move || {
                        let _ = tx.send(check_for_updates(&url));
                    });
                }
            });
            if let Some(st) = &self.update_status {
                ui.add_space(6.0);
                match st {
                    UpdateStatus::UpToDate(v) => {
                        ui.label(
                            RichText::new(format!("OrdoDisk v{} est à jour.", v)).color(GREEN),
                        );
                    }
                    UpdateStatus::Available { version, url } => {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Nouvelle version disponible : v{}", version))
                                    .color(GOLD)
                                    .strong(),
                            );
                            if !url.is_empty() && ui.button("Ouvrir la mise à jour").clicked() {
                                open_url(url);
                            }
                        });
                    }
                    UpdateStatus::Info(msg) => {
                        ui.label(RichText::new(msg).color(TEXT_MUTED));
                    }
                }
            }
        });

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button("Réinitialiser les paramètres").clicked() {
                self.settings = AppSettings::default();
                changed = true;
            }
            if ui.button("Ouvrir le dossier de données").clicked() {
                reveal_in_explorer(&app_data_dir());
            }
        });

        if changed {
            save_settings(&self.settings);
        }
    }
}

fn draw_file_suggestion_list(
    ui: &mut egui::Ui,
    items: &mut [crate::model::FileSuggestion],
    query: &str,
    cat_filter: Option<Category>,
) {
    if items.is_empty() {
        ui.label(RichText::new("Aucun élément dans cette catégorie.").color(TEXT_MUTED));
        return;
    }
    let mut shown = 0usize;
    for s in items.iter_mut() {
        if let Some(cf) = cat_filter {
            if s.category != cf {
                continue;
            }
        }
        let src_str = s.source.to_string_lossy();
        if !query.is_empty() && !src_str.to_lowercase().contains(query) {
            continue;
        }
        shown += 1;
        if shown > 300 {
            ui.label(
                RichText::new("Affichage limité à 300 éléments — utilisez le filtre pour affiner.")
                    .color(GOLD),
            );
            break;
        }
        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut s.selected, "");
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{} {}", s.category.badge(), s.subcategory))
                                .color(GOLD)
                                .strong(),
                        );
                        ui.label(
                            RichText::new(format_bytes(s.size_bytes))
                                .size(11.5)
                                .color(TEAL),
                        );
                        ui.label(RichText::new(&s.reason).size(11.5).color(TEXT_MUTED));
                    });
                    ui.label(RichText::new(src_str.as_ref()).size(12.0).color(TEXT_MAIN));
                    ui.label(
                        RichText::new(format!("-> {}", s.destination.display()))
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Ouvrir").clicked() {
                        reveal_in_explorer(&s.source);
                    }
                });
            });
        });
        ui.add_space(5.0);
    }
}

fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .rounding(Rounding::same(10.0))
        .inner_margin(14.0)
}

fn score_color(score: u8) -> Color32 {
    match score {
        0..=39 => RED,
        40..=69 => GOLD,
        _ => GREEN,
    }
}

fn load_logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let bytes = include_bytes!("../../logo.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &img.into_raw());
    Some(ctx.load_texture("ordodisk_logo", color_image, egui::TextureOptions::LINEAR))
}

fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_DARK;
    visuals.panel_fill = BG_DARK;
    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.inactive.bg_fill = BG_CARD_ALT;
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(44, 54, 72);
    visuals.widgets.active.bg_fill = Color32::from_rgb(56, 68, 90);
    visuals.selection.bg_fill = Color32::from_rgb(60, 82, 110);
    ctx.set_visuals(visuals);
}
