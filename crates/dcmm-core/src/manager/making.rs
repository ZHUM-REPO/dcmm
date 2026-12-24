//! Mods made here: colors, pictures, sounds and effects of a hero.

use super::*;

impl Manager {
    /// The name the game has for a hero (`ghost` for Lady Geist).
    pub fn hero_code(&self, hero: &str) -> Option<String> {
        let key = heroes::hero_key(hero);
        self.heroes.entries().into_iter().find(|(_, name)| heroes::hero_key(name) == key).map(|(code, _)| code)
    }

    /// Collects what a changed skin is made of.
    pub fn paint_job(&mut self, from: &PaintFrom) -> Result<PaintJob> {
        let (sources, own) = self.preview_sources(from, crate::preview::With::Mod, true)?;
        Ok(match from {
            PaintFrom::Hero { hero } => {
                let pictures = self.hero_picture_files(hero);
                PaintJob { sources, own, parts: Vec::new(), from: None, from_name: hero.clone(), hero: Some(hero.clone()), pictures, nsfw: false }
            }
            PaintFrom::Mod { id, unit } => {
                let units = self.shown_units(id, *unit, true)?;
                let hero = self.get_mod(id)?.hero.clone();
                let pictures = hero.as_deref().map(|h| self.hero_picture_files(h)).unwrap_or_default();
                let m = self.get_mod(id)?;
                let parts = crate::recolored::parts_of(&units.iter().map(|i| &m.units[*i]).collect::<Vec<_>>(), &self.paths.mod_dir(id));
                // A second change still starts from the first skin.
                let (from, from_name) = match &m.recolored {
                    Some(r) if m.changes_unit().is_some() => (r.from.clone(), r.from_name.clone()),
                    _ => (Some(m.id.clone()), m.name.clone()),
                };
                PaintJob { sources, own, parts, from, from_name, hero, pictures, nsfw: m.nsfw }
            }
        })
    }

    /// Adds a skin with other colors or fewer parts to the library, or changes
    /// one made this way again. `changes` is the VPK with what differs.
    pub fn add_painted(&mut self, job: &PaintJob, changes: &Path, request: &PaintRequest, enable_new: bool) -> Result<InstalledMod> {
        check_cover(request.cover.as_deref())?;
        let name = request.name.trim();
        if name.is_empty() {
            return Err(Error::invalid("the skin needs a name"));
        }
        if let Some(id) = &request.replace {
            if self.get_mod(id)?.recolored.is_none() {
                return Err(Error::invalid("only a skin changed with DCMM can be changed again"));
            }
        }
        let colors = !request.recolor.is_none();
        let hidden: Vec<String> = request.hidden.iter().map(|p| p.to_ascii_lowercase()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        let size = fs::metadata(changes).ctx("inspect", changes)?.len();
        let label = crate::model::changes_label(colors, !hidden.is_empty());
        let mut parts = vec![archive::VpkPart { label: label.into(), path: changes.to_path_buf(), chunks: Vec::new(), size }];
        parts.extend(job.parts.iter().cloned());
        let meta = ModMeta {
            name: name.to_string(),
            category: Some("Skins".into()),
            hero: job.hero.clone(),
            thumbnail: request.cover.clone(),
            description: Some({
                let what = if hidden.is_empty() { "with other colors" } else if !colors { "without some of its parts" } else { "with other colors and without some of its parts" };
                match &job.from {
                    Some(_) => format!("\"{}\" {what}, made with DCMM.", job.from_name),
                    None => format!("{} {what}, made with DCMM.", job.from_name),
                }
            }),
            nsfw: job.nsfw,
            source: Some(ModSource::Local { original_path: String::new() }),
            ..ModMeta::default()
        };
        let made = self.install_from(InstallFrom::Own(&parts), meta, request.replace.as_deref(), None, enable_new)?;
        let id = made.id.clone();
        let m = self.get_mod_mut(&id)?;
        m.recolored = Some(Recolored {
            from: job.from.clone(),
            from_name: job.from_name.clone(),
            model: request.model.clone(),
            recolor: request.recolor.clone(),
            pictures: request.pictures && colors,
            hidden: hidden.clone(),
        });
        if request.replace.is_some() {
            // The name can be changed along with the skin.
            m.name = name.to_string();
        }
        self.save_library()?;

        let source = match &request.from {
            PaintFrom::Mod { id: source, .. } if request.replace.is_none() => Some(source.clone()),
            _ => None,
        };
        if let Some(source) = source {
            // Next to the skin it was made from, just above it.
            let profile = self.profiles.active_mut();
            let mut order: Vec<String> = profile.entries.iter().map(|e| e.mod_id.clone()).filter(|e| *e != id).collect();
            let at = order.iter().position(|e| *e == source).unwrap_or(0);
            order.insert(at, id.clone());
            profile.reorder(&order);
            if request.instead {
                profile.set_enabled(&source, false);
            }
            self.save_profiles()?;
            if request.instead {
                self.forget_held(&[&source])?;
            }
        }
        log::info!(
            "\"{name}\" ({id}): {} with {} change(s) of color and {} hidden part(s){}{}",
            job.from_name,
            request.recolor.changes.len(),
            hidden.len(),
            if request.replace.is_some() { ", in place of what was changed before" } else { "" },
            if request.instead { "; it takes the place of the skin it was made from" } else { "" }
        );
        self.get_mod(&id).cloned()
    }

    /// The files of a hero's pictures; empty when the game does not say.
    pub(super) fn hero_picture_files(&mut self, hero: &str) -> Vec<String> {
        self.hero_pictures(hero).map(|files| files.into_iter().map(|f| f.1).collect()).unwrap_or_else(|e| {
            log::warn!("the pictures of {hero} were not found: {e}");
            Vec::new()
        })
    }

    pub(super) fn hero_pictures(&mut self, hero: &str) -> Result<Vec<(heropics::Kind, String)>> {
        let code = self.hero_code(hero).ok_or_else(|| Error::invalid(format!("{hero} is not a hero DCMM knows")))?;
        heropics::files(&self.preview_game(), &code).map_err(Error::invalid)
    }

    /// The pictures the game's interface shows of a hero: as the game has
    /// them, or as a mod of the library (`id`) shows them.
    pub fn read_hero_pictures(&mut self, hero: &str, id: Option<&str>) -> Result<Vec<heropics::Picture>> {
        let files = self.hero_pictures(hero)?;
        let mut archives = match id {
            Some(id) => self.preview_archives(id)?,
            None => Vec::new(),
        };
        let own = archives.len();
        archives.extend(self.preview_game().archives);
        let pictures = heropics::read(&crate::preview::Sources { archives }, own, &files);
        if pictures.is_empty() {
            return Err(Error::invalid(format!("the game's pictures of {hero} could not be read")));
        }
        Ok(pictures)
    }

    /// Makes a mod out of pictures the player chose for a hero, or changes
    /// one made this way: what is not named in the request stays.
    pub fn save_hero_pictures(&mut self, request: &PicturesRequest, enable_new: bool) -> Result<InstalledMod> {
        check_cover(request.cover.as_deref())?;
        let name = request.name.trim();
        if name.is_empty() {
            return Err(Error::invalid("the mod needs a name"));
        }
        let files = self.hero_pictures(&request.hero)?;
        let game = self.preview_game();
        let mut kept: Vec<(heropics::Kind, String, Vec<u8>)> = Vec::new();
        if let Some(id) = &request.replace {
            if self.get_mod(id)?.pictures.as_ref().is_none_or(|p| p.hero != request.hero) {
                return Err(Error::invalid(format!("this mod does not hold pictures of {}", request.hero)));
            }
            let mine = crate::preview::Sources { archives: self.preview_archives(id)? };
            let mut found = mine.get(&files.iter().map(|f| f.1.clone()).collect());
            let stays = |kind: &heropics::Kind| !request.drop.contains(kind) && !request.pictures.iter().any(|(k, _)| k == kind);
            kept.extend(files.iter().filter(|(kind, _)| stays(kind)).filter_map(|(kind, path)| Some((*kind, path.clone(), found.remove(path)?.1))));
        }
        for (kind, pixels) in &request.pictures {
            let Some((_, path)) = files.iter().find(|f| f.0 == *kind) else {
                return Err(Error::invalid(format!("the game has no such picture of {}", request.hero)));
            };
            let (_, original) = game.get(&std::collections::BTreeSet::from([path.clone()])).remove(path).ok_or_else(|| Error::invalid(format!("{path} was not found in the game")))?;
            kept.push((*kind, path.clone(), heropics::replace(&original, pixels).map_err(Error::invalid)?));
        }
        if kept.is_empty() {
            return Err(Error::invalid("no picture was chosen"));
        }
        kept.sort_by_key(|k| k.0);
        let kinds: Vec<heropics::Kind> = kept.iter().map(|k| k.0).collect();
        let folder = self.paths.tmp_dir().join(util::new_id("pictures"));
        let file = folder.join("pictures.vpk");
        let made = vpk::write_vpk(&file, &kept.into_iter().map(|(_, path, bytes)| (path, bytes)).collect::<Vec<_>>()).and_then(|()| {
            let meta = made_for(&request.hero, name, request.cover.as_deref(), "Pictures of {} for the game's interface, made with DCMM.");
            self.add_own_file(crate::model::PICTURES_LABEL, &file, meta, request.replace.as_deref(), enable_new)
        });
        if let Err(e) = util::remove_dir_if_exists(&folder) {
            log::warn!("could not clean up {}: {e}", folder.display());
        }
        let id = made?;
        self.get_mod_mut(&id)?.pictures = Some(HeroPictures { hero: request.hero.clone(), kinds: kinds.clone() });
        self.save_library()?;
        log::info!("\"{name}\" ({id}): {} picture(s) of {}: {kinds:?}", kinds.len(), request.hero);
        self.get_mod(&id).cloned()
    }

    /// Puts a VPK made here into the library: as a new mod, or as the only
    /// file of one that was made this way before.
    pub(super) fn add_own_file(&mut self, label: &str, file: &Path, meta: ModMeta, replace: Option<&str>, enable_new: bool) -> Result<String> {
        let size = fs::metadata(file).ctx("inspect", file)?.len();
        let parts = [archive::VpkPart { label: label.into(), path: file.to_path_buf(), chunks: Vec::new(), size }];
        let name = meta.name.clone();
        let id = self.install_from(InstallFrom::Own(&parts), meta, replace, None, enable_new)?.id;
        self.get_mod_mut(&id)?.name = name;
        Ok(id)
    }

    /// Where the sounds of a hero are found, with those of a mod (`id`) made
    /// for this hero before.
    pub fn sound_place(&mut self, hero: &str, id: Option<&str>) -> Result<crate::herosounds::Place> {
        let code = self.hero_code(hero).ok_or_else(|| Error::invalid(format!("{hero} is not a hero DCMM knows")))?;
        let own = match id {
            Some(id) if self.get_mod(id)?.sounds.as_ref().is_none_or(|s| s.hero != hero) => return Err(Error::invalid(format!("this mod does not hold sounds of {hero}"))),
            Some(id) => self.preview_archives(id)?,
            None => Vec::new(),
        };
        let words = self.game()?.citadel().join("resource").join("localization");
        Ok(crate::herosounds::Place { game: self.preview_game(), own: crate::preview::Sources { archives: own }, words, heroes: self.heroes.clone(), code })
    }

    /// Puts a VPK with sounds the player chose for a hero into the library.
    /// `count`: how many it holds.
    pub fn add_hero_sounds(&mut self, request: &crate::herosounds::SoundsRequest, file: &Path, count: usize, enable_new: bool) -> Result<InstalledMod> {
        check_cover(request.cover.as_deref())?;
        let name = request.name.trim();
        if name.is_empty() {
            return Err(Error::invalid("the mod needs a name"));
        }
        let meta = made_for(&request.hero, name, request.cover.as_deref(), "Sounds of {}, made with DCMM.");
        let id = self.add_own_file(crate::model::SOUNDS_LABEL, file, meta, request.replace.as_deref(), enable_new)?;
        self.get_mod_mut(&id)?.sounds = Some(HeroSounds { hero: request.hero.clone(), count });
        self.save_library()?;
        log::info!("\"{name}\" ({id}): {count} sound(s) of {}", request.hero);
        self.get_mod(&id).cloned()
    }

    /// Where the effects of a hero's abilities are found.
    pub fn effects_place(&mut self, hero: &str) -> Result<crate::herofx::Place> {
        let code = self.hero_code(hero).ok_or_else(|| Error::invalid(format!("{hero} is not a hero DCMM knows")))?;
        let words = self.game()?.citadel().join("resource").join("localization");
        Ok(crate::herofx::Place { game: self.preview_game(), words, heroes: self.heroes.clone(), code })
    }

    /// Puts effects in other colors into the library: as a new mod, or in
    /// place of what one made this way had. `file` is the VPK with them.
    pub fn add_hero_effects(&mut self, request: &crate::herofx::EffectsRequest, file: &Path, count: usize, enable_new: bool) -> Result<InstalledMod> {
        check_cover(request.cover.as_deref())?;
        let name = request.name.trim();
        if name.is_empty() {
            return Err(Error::invalid("the mod needs a name"));
        }
        if let Some(id) = &request.replace {
            if self.get_mod(id)?.effects.as_ref().is_none_or(|e| e.hero != request.hero) {
                return Err(Error::invalid(format!("this mod does not hold effects of {}", request.hero)));
            }
        }
        let meta = made_for(&request.hero, name, request.cover.as_deref(), "The abilities of {} in other colors, made with DCMM.");
        let id = self.add_own_file(crate::model::EFFECTS_LABEL, file, meta, request.replace.as_deref(), enable_new)?;
        let colors = request.colors.iter().map(|(group, recolor)| (group.clone(), recolor.clone())).collect();
        self.get_mod_mut(&id)?.effects = Some(HeroEffects { hero: request.hero.clone(), count, colors });
        self.save_library()?;
        log::info!("\"{name}\" ({id}): {count} effect file(s) of {} in other colors", request.hero);
        self.get_mod(&id).cloned()
    }
}

/// What the library says about a mod made here for a hero.
fn made_for(hero: &str, name: &str, cover: Option<&str>, about: &str) -> ModMeta {
    ModMeta {
        name: name.to_string(),
        hero: Some(hero.to_string()),
        thumbnail: cover.map(str::to_string),
        description: Some(about.replace("{}", hero)),
        source: Some(ModSource::Local { original_path: String::new() }),
        ..ModMeta::default()
    }
}

/// A cover is stored with the library, so it has to be a small picture.
pub(super) fn check_cover(cover: Option<&str>) -> Result<()> {
    const MAX_COVER: usize = 2 * 1024 * 1024;
    match cover {
        Some(cover) if !cover.starts_with("data:image/") || cover.len() > MAX_COVER => Err(Error::invalid("the cover must be a picture of at most 2 MB")),
        _ => Ok(()),
    }
}
