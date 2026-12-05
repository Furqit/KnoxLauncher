use super::super::*;
use super::BROWSE_PAGE;

type BrowseFetch = (Vec<workshop::WorkshopItem>, Vec<workshop::WorkshopItem>, u32, u64, u32);

fn prefetch_window(page: u32, next: u32, total_pages: u32) -> Option<(u32, u32)> {
    let ahead_last = page.saturating_add(2);
    let ahead_last = if total_pages > 0 { ahead_last.min(total_pages) } else { ahead_last };
    (next <= ahead_last).then_some((next, ahead_last))
}

impl KnoxApp {
    fn load_previews(&mut self, cx: &mut Context<Self>) {
        let mut items = self.browse_stream.clone();
        for item in &self.browse_items {
            if !items.iter().any(|existing| existing.id == item.id) {
                items.push(item.clone());
            }
        }
        if items.is_empty() {
            return;
        }
        let mut ready: Vec<String> = Vec::new();
        let mut pending = Vec::new();
        for item in items {
            if workshop::thumbnail_ready(&item.id) {
                ready.push(item.id.clone());
            } else {
                pending.push(item);
            }
        }
        self.browse_previews.extend(ready);
        if pending.is_empty() {
            cx.notify();
            return;
        }
        let ids: Vec<String> = pending.iter().map(|item| item.id.clone()).collect();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .spawn(async move { workshop::download_previews(&pending) })
                .await;
            let _ = this.update(cx, |this, cx| {
                for id in ids {
                    if workshop::thumbnail_ready(&id) {
                        this.browse_previews.insert(id);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(in crate::ui) fn open_workshop_item(&mut self, id: String, cx: &mut Context<Self>) {
        self.browse_open = Some(id.clone());
        self.browse_detail_loading = Some(id.clone());
        self.browse_images.clear();
        self.browse_blocks = self
            .browse_items
            .iter()
            .find(|item| item.id == id)
            .map(|item| crate::ui::workshop_body::blocks(&item.description))
            .unwrap_or_default();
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
            let fresh_for_update = fresh.clone();
            let blocks_for_update =
                fresh.as_ref().map(|item| crate::ui::workshop_body::blocks(&item.description));
            let images_for_update = images.clone();
            let _ = this.update(cx, |this, cx| {
                if this.browse_generation != generation
                    || this.browse_open.as_deref() != Some(id.as_str())
                {
                    if this.browse_detail_loading.as_deref() == Some(id.as_str()) {
                        this.browse_detail_loading = None;
                    }
                    return;
                }
                if let Some(mut fresh) = fresh_for_update
                    && let Some(existing) =
                        this.browse_items.iter_mut().find(|item| item.id == fresh.id)
                {
                    if fresh.creator_name.is_none() {
                        fresh.creator_name = existing.creator_name.clone();
                    }
                    *existing = fresh;
                }
                if let Some(blocks) = blocks_for_update {
                    this.browse_blocks = blocks;
                }
                for url in &images_for_update {
                    this.cache_description_image(url);
                }
                this.browse_detail_loading = None;
                cx.notify();
            });
            if images.is_empty() {
                return;
            }
            let urls = images.clone();
            for chunk in urls.chunks(8) {
                let batch = chunk.to_vec();
                let work = batch.clone();
                cx.background_executor()
                    .spawn(async move { workshop::download_description_images(&work) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.browse_generation != generation
                        || this.browse_open.as_deref() != Some(id.as_str())
                    {
                        return;
                    }
                    for url in &batch {
                        this.cache_description_image(url);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn cache_description_image(&mut self, url: &str) {
        if let Some(path) = workshop::description_image_path(url)
            && workshop::preview_ready(&path)
        {
            self.browse_images.insert(url.to_owned(), path);
        }
    }

    pub(in crate::ui) fn refresh_browse_caches(&mut self) {
        self.browse_updates.clear();
        self.browse_installed.clear();
        for entry in &self.session.mods {
            if let Some(id) = entry.workshop_id {
                self.browse_installed.insert(id.to_string());
            }
        }
        let times = workshop::installed_times();
        for item in self.browse_stream.iter().chain(self.browse_items.iter()) {
            if workshop::thumbnail_ready(&item.id) {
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

    fn browse_tags(&self) -> Vec<String> {
        let mut tags = Vec::new();
        if self.browse_filters.categories.len() == 1 {
            tags.push(self.browse_filters.categories[0].to_owned());
        }
        if let Some(build) = self.browse_filters.build {
            tags.push(build.to_owned());
        }
        tags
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
        let tags = self.browse_tags();
        let days = self.browse_filters.days;
        let key = format!("{query}|{sort:?}|{tags:?}|{days:?}");
        if self.browse_stream_key != key {
            self.browse_stream.clear();
            self.browse_stream_page = 1;
            self.browse_stream_first = 1;
            self.browse_stream_key = key.clone();
        }
        if page < self.browse_stream_first {
            self.browse_stream.clear();
            self.browse_stream_first = page;
            self.browse_stream_page = page;
        }
        let start = usize::try_from(page - self.browse_stream_first).unwrap_or(0) * BROWSE_PAGE;
        if start + BROWSE_PAGE <= self.browse_stream.len() {
            self.browse_items = self.browse_stream[start..start + BROWSE_PAGE].to_vec();
            self.browse_loading = false;
            self.refresh_browse_caches();
            self.grid_generation += 1;
            self.load_previews(cx);
            self.start_creator_lookup(cx);
            self.prefetch_browse(cx);
            cx.notify();
            return;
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
            self.browse_stream_first = 1;
            self.browse_loading = false;
            self.refresh_browse_caches();
            self.grid_generation += 1;
            self.prefetch_browse(cx);
            cx.notify();
            return;
        }
        let save_key = key.clone();
        let page_key = key.clone();
        let stream = self.browse_stream.clone();
        let first = self.browse_stream_first;
        let stream_page = self.browse_stream_page;
        let total_hint = self.browse_total;
        self.browse_loading = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let job: Result<BrowseFetch, workshop::WorkshopError> = cx
                .background_executor()
                .spawn(async move {
                    let refs: Vec<&str> = tags.iter().map(String::as_str).collect();
                    let mut stream = stream;
                    let mut first = first;
                    let mut next = stream_page.max(1);
                    let mut total = total_hint;
                    let target =
                        usize::try_from(page.saturating_sub(first)).unwrap_or(0) * BROWSE_PAGE;
                    loop {
                        if stream.len() >= target + BROWSE_PAGE {
                            break;
                        }
                        if total > 0
                            && u64::from(next.saturating_sub(1)) * workshop::PAGE_SIZE as u64
                                >= total
                        {
                            break;
                        }
                        let (mut items, mut page_total) =
                            if let Some(cached) = workshop::load_browse_page(&page_key, next) {
                                (cached.items, cached.total)
                            } else {
                                let (items, page_total) =
                                    workshop::browse(&query, sort, next, &refs, days)?;
                                workshop::save_browse_page(&page_key, next, &items, page_total);
                                (items, page_total)
                            };
                        if items.is_empty()
                            && total > 0
                            && u64::from(next.saturating_sub(1)) * (workshop::PAGE_SIZE as u64)
                                < total
                        {
                            (items, page_total) =
                                workshop::browse(&query, sort, next, &refs, days)?;
                            workshop::save_browse_page(&page_key, next, &items, page_total);
                        }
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
                    let keep_first = page.saturating_sub(4).max(1);
                    while first < keep_first && stream.len() >= BROWSE_PAGE {
                        stream.drain(..BROWSE_PAGE);
                        first += 1;
                    }
                    let start =
                        usize::try_from(page.saturating_sub(first)).unwrap_or(0) * BROWSE_PAGE;
                    let end = (start + BROWSE_PAGE).min(stream.len());
                    let items =
                        if start < stream.len() { stream[start..end].to_vec() } else { Vec::new() };
                    Ok((items, stream, next, total, first))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.browse_generation != generation {
                    return;
                }
                this.browse_loading = false;
                match job {
                    Ok((items, stream, next, total, first)) => {
                        this.browse_items = items;
                        this.browse_stream = stream;
                        this.browse_stream_page = next;
                        this.browse_stream_first = first;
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
                        this.prefetch_browse(cx);
                    }
                    Err(error) => this.fail("Workshop search failed", &error, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn prefetch_browse(&mut self, cx: &mut Context<Self>) {
        if self.browse_prefetching || self.browse_loading || self.browse_stream.is_empty() {
            return;
        }
        if false && std::env::var_os("KNOX_NO_DIALOGS").is_some() {
            return;
        }
        let query = self.browse_query.clone();
        let sort = self.browse_sort;
        let tags = self.browse_tags();
        let days = self.browse_filters.days;
        let key = format!("{query}|{sort:?}|{tags:?}|{days:?}");
        if self.browse_stream_key != key {
            return;
        }
        let page = self.browse_page.max(1);
        let first = self.browse_stream_first;
        let next = self.browse_stream_page.max(1);
        if page < first {
            return;
        }
        let total_pages = if self.browse_total > 0 {
            self.browse_total.div_ceil(BROWSE_PAGE as u64).min(u64::from(u32::MAX)) as u32
        } else {
            0
        };
        let Some((from, to)) = prefetch_window(page, next, total_pages) else {
            return;
        };
        let page_key = key.clone();
        self.browse_prefetching = true;
        cx.spawn(async move |this, cx| {
            let job = cx
                .background_executor()
                .spawn(async move {
                    let refs: Vec<&str> = tags.iter().map(String::as_str).collect();
                    let mut items = Vec::new();
                    let mut next_page = next;
                    let mut failed = false;
                    for page in from..=to {
                        let found =
                            if let Some(cached) = workshop::load_browse_page(&page_key, page) {
                                cached.items
                            } else {
                                match workshop::browse(&query, sort, page, &refs, days) {
                                    Ok((found, total)) => {
                                        workshop::save_browse_page(&page_key, page, &found, total);
                                        found
                                    }
                                    Err(_) => {
                                        failed = true;
                                        break;
                                    }
                                }
                            };
                        if found.is_empty() {
                            failed = true;
                            break;
                        }
                        items.extend(found);
                        next_page = page + 1;
                    }
                    (items, next_page, failed)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.browse_prefetching = false;
                let (items, next_page, failed) = job;
                if this.browse_stream_key == key
                    && this.browse_stream_first == first
                    && this.browse_stream_page == next
                    && !this.browse_loading
                {
                    if !items.is_empty() {
                        this.browse_stream.extend(items);
                        this.browse_stream_page = next_page;
                    }
                    this.load_previews(cx);
                    cx.notify();
                }
                if !failed {
                    this.prefetch_browse(cx);
                }
            });
        })
        .detach();
    }
}
