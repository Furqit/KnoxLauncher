use super::super::*;
use super::BROWSE_PAGE;

impl KnoxApp {
    fn load_previews(&mut self, cx: &mut Context<Self>) {
        let items = self.browse_items.clone();
        if items.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            for chunk in items.chunks(8) {
                let chunk: Vec<workshop::WorkshopItem> = chunk.to_vec();
                let work = chunk.clone();
                cx.background_executor()
                    .spawn(async move { workshop::download_previews(&work) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    for item in &chunk {
                        if let Some(path) = workshop::preview_path(&item.id)
                            && workshop::preview_ready(&path)
                        {
                            this.browse_previews.insert(item.id.clone());
                        }
                    }
                    this.grid_generation += 1;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(in crate::ui) fn open_workshop_item(&mut self, id: String, cx: &mut Context<Self>) {
        self.browse_open = Some(id.clone());
        self.browse_detail_loading = Some(id.clone());
        cx.notify();
        let generation = self.browse_generation;
        cx.spawn(async move |this, cx| {
            let detail_id = id.clone();
            let detail = cx
                .background_executor()
                .spawn(async move { workshop::details(std::slice::from_ref(&detail_id)) })
                .await;
            let fresh = detail.ok().and_then(|items| items.into_iter().next());
            let images = fresh
                .as_ref()
                .map(|item| crate::ui::workshop_body::image_urls(&item.description))
                .unwrap_or_default();
            if !images.is_empty() {
                let urls = images.clone();
                cx.background_executor()
                    .spawn(async move { workshop::download_description_images(&urls) })
                    .await;
            }
            let _ = this.update(cx, |this, cx| {
                if this.browse_generation != generation
                    || this.browse_open.as_deref() != Some(id.as_str())
                {
                    if this.browse_detail_loading.as_deref() == Some(id.as_str()) {
                        this.browse_detail_loading = None;
                    }
                    return;
                }
                if let Some(fresh) = fresh
                    && let Some(existing) =
                        this.browse_items.iter_mut().find(|item| item.id == fresh.id)
                {
                    *existing = fresh;
                }
                for url in &images {
                    if let Some(path) = workshop::description_image_path(url)
                        && workshop::preview_ready(&path)
                    {
                        this.browse_images.insert(url.clone(), path);
                    }
                }
                this.browse_detail_loading = None;
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn refresh_browse_caches(&mut self) {
        self.browse_previews.clear();
        self.browse_updates.clear();
        self.browse_installed.clear();
        for entry in &self.session.mods {
            if let Some(id) = entry.workshop_id {
                self.browse_installed.insert(id.to_string());
            }
        }
        let times = workshop::installed_times();
        for item in &self.browse_items {
            if let Some(path) = workshop::preview_path(&item.id)
                && workshop::preview_ready(&path)
            {
                self.browse_previews.insert(item.id.clone());
            }
            let installed = self.browse_installed.contains(&item.id);
            if installed && self.workshop_updated(item, &times) {
                self.browse_updates.insert(item.id.clone());
            }
        }
    }

    fn start_creator_lookup(&mut self, cx: &mut Context<Self>) {
        let generation = self.browse_generation;
        let mut ids: Vec<String> = self
            .browse_items
            .iter()
            .filter(|item| item.creator_name.is_none() && !item.creator.is_empty())
            .map(|item| item.creator.clone())
            .collect();
        ids.sort();
        ids.dedup();
        if ids.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let names = cx
                .background_executor()
                .spawn(async move {
                    let mut names = Vec::with_capacity(ids.len());
                    for chunk in ids.chunks(6) {
                        std::thread::scope(|scope| {
                            let handles: Vec<_> = chunk
                                .iter()
                                .map(|id| {
                                    let id = id.clone();
                                    scope.spawn(move || {
                                        let name = workshop::creator_name(&id);
                                        (id, name)
                                    })
                                })
                                .collect();
                            for handle in handles {
                                if let Ok(pair) = handle.join() {
                                    names.push(pair);
                                }
                            }
                        });
                    }
                    names
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let mut changed = false;
                for item in &mut this.browse_items {
                    if item.creator_name.is_none()
                        && let Some((_, Some(name))) =
                            names.iter().find(|(id, _)| id == &item.creator)
                    {
                        item.creator_name = Some(name.clone());
                        changed = true;
                    }
                }
                if changed {
                    if this.browse_generation == generation && this.browse_page == 1 {
                        workshop::save_browse_cache(
                            &this.browse_stream_key,
                            &this.browse_items,
                            this.browse_total,
                        );
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(in crate::ui) fn schedule_browse_search(&mut self, cx: &mut Context<Self>) {
        self.browse_search_seq = self.browse_search_seq.wrapping_add(1);
        let seq = self.browse_search_seq;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(350)).await;
            let _ = this.update(cx, |this, cx| {
                if this.browse_search_seq == seq
                    && this.screen == Screen::Browse
                    && this.browse_query != this.browse_last_fetched
                {
                    this.browse_page = 1;
                    this.fetch_browse(cx);
                }
            });
        })
        .detach();
    }

    pub(in crate::ui) fn fetch_browse(&mut self, cx: &mut Context<Self>) {
        self.browse_last_fetched = self.browse_query.clone();
        self.browse_generation = self.browse_generation.wrapping_add(1);
        let generation = self.browse_generation;
        if let Some(id) = workshop::parse_id(&self.browse_query) {
            self.browse_loading = true;
            cx.notify();
            cx.spawn(async move |this, cx| {
                let job = cx
                    .background_executor()
                    .spawn(async move { workshop::details(std::slice::from_ref(&id)) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.browse_generation != generation {
                        return;
                    }
                    this.browse_loading = false;
                    match job {
                        Ok(items) if !items.is_empty() => {
                            let count = items.len();
                            this.browse_items = items;
                            this.browse_total = count as u64;
                            this.refresh_browse_caches();
                            this.grid_generation += 1;
                            this.load_previews(cx);
                            this.start_creator_lookup(cx);
                            this.message(format!("Loaded {count} Workshop item(s)"), cx);
                        }
                        Ok(_) => this.message("That Workshop item was not found", cx),
                        Err(error) => this.fail("Could not fetch the Workshop item", &error, cx),
                    }
                    cx.notify();
                });
            })
            .detach();
            return;
        }

        let query = self.browse_query.clone();
        let sort = self.browse_sort;
        let page = self.browse_page;
        let mut tags: Vec<String> = Vec::new();
        if self.browse_categories.len() == 1 {
            tags.push(self.browse_categories[0].to_owned());
        } else if self.browse_categories.is_empty()
            && let Some(category) = self.browse_category
        {
            tags.push(category.to_owned());
        }
        if let Some(build) = self.browse_build {
            tags.push(build.to_owned());
        }
        let days = self.browse_days;
        let key = format!("{query}|{sort:?}|{tags:?}|{days:?}");
        if self.browse_stream_key != key {
            self.browse_stream.clear();
            self.browse_stream_page = 1;
            self.browse_stream_key = key.clone();
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        if page == 1
            && let Some(cache) = workshop::load_browse_cache()
            && cache.key == key
            && now.saturating_sub(cache.saved_at) < 600
            && !cache.items.is_empty()
        {
            self.browse_items = cache.items.clone();
            self.browse_total = cache.total;
            self.browse_stream = cache.items;
            self.browse_stream_page = 2;
            self.browse_loading = false;
            self.refresh_browse_caches();
            self.grid_generation += 1;
            cx.notify();
            return;
        }
        let save_key = key.clone();
        let stream = self.browse_stream.clone();
        let stream_page = self.browse_stream_page;
        let total_hint = self.browse_total;
        let start = usize::try_from(page).unwrap_or(1).saturating_sub(1) * BROWSE_PAGE;
        self.browse_loading = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let job: Result<
                (Vec<workshop::WorkshopItem>, Vec<workshop::WorkshopItem>, u32, u64),
                workshop::WorkshopError,
            > = cx
                .background_executor()
                .spawn(async move {
                    let refs: Vec<&str> = tags.iter().map(String::as_str).collect();
                    let mut stream = stream;
                    let mut next = stream_page.max(1);
                    let mut total = total_hint;
                    loop {
                        if stream.len() >= start + BROWSE_PAGE {
                            break;
                        }
                        if total > 0
                            && u64::from(next.saturating_sub(1)) * workshop::PAGE_SIZE as u64
                                >= total
                        {
                            break;
                        }
                        let (items, page_total) =
                            workshop::browse(&query, sort, next, &refs, days)?;
                        total = page_total;
                        if items.is_empty() {
                            break;
                        }
                        stream.extend(items);
                        next += 1;
                        if next > 1000 {
                            break;
                        }
                    }
                    let end = (start + BROWSE_PAGE).min(stream.len());
                    let items =
                        if start < stream.len() { stream[start..end].to_vec() } else { Vec::new() };
                    Ok((items, stream, next, total))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.browse_generation != generation {
                    return;
                }
                this.browse_loading = false;
                match job {
                    Ok((items, stream, next, total)) => {
                        let count = items.len();
                        this.browse_items = items;
                        this.browse_stream = stream;
                        this.browse_stream_page = next;
                        this.browse_total = total;
                        this.refresh_browse_caches();
                        this.grid_generation += 1;
                        if this.browse_page == 1 && save_key == this.browse_stream_key {
                            workshop::save_browse_cache(&save_key, &this.browse_items, total);
                        }
                        let kept =
                            this.browse_items.iter().filter(|item| this.browse_keeps(item)).count();
                        if kept == 0
                            && this.browse_page < 3
                            && this.has_local_filters()
                            && !this.browse_items.is_empty()
                        {
                            this.browse_page += 1;
                            this.fetch_browse(cx);
                            return;
                        }
                        this.load_previews(cx);
                        this.start_creator_lookup(cx);
                        if count == 0 {
                            this.message("No Workshop results", cx);
                        } else {
                            this.message(format!("{count} of {total} results"), cx);
                        }
                    }
                    Err(error) => this.fail("Workshop search failed", &error, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
