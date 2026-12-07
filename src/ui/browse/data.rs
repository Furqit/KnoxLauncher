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
        let mut items = self.browse.browse_stream.clone();
        for item in &self.browse.browse_items {
            if !items.iter().any(|existing| existing.id == item.id) {
                items.push(item.clone());
            }
        }
        if items.is_empty() {
            return;
        }
        let mut ready: Vec<(String, PathBuf)> = Vec::new();
        let mut pending = Vec::new();
        for item in items {
            if let Some(path) = workshop::display_thumbnail(&item.id) {
                ready.push((item.id.clone(), path));
            } else {
                pending.push(item);
            }
        }
        for (id, path) in ready {
            self.browse.browse_previews.insert(id, path);
        }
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
                    if let Some(path) = workshop::display_thumbnail(&id) {
                        this.browse.browse_previews.insert(id, path);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(in crate::ui) fn open_workshop_item(&mut self, id: String, cx: &mut Context<Self>) {
        self.browse.browse_open = Some(id.clone());
        self.browse.browse_detail_loading = Some(id.clone());
        self.browse.browse_images.clear();
        self.browse.browse_blocks = self
            .browse
            .browse_items
            .iter()
            .find(|item| item.id == id)
            .map(|item| crate::ui::workshop_body::blocks(&item.description))
            .unwrap_or_default();
        cx.notify();
        let generation = self.browse.browse_generation;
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
                if this.browse.browse_generation != generation
                    || this.browse.browse_open.as_deref() != Some(id.as_str())
                {
                    if this.browse.browse_detail_loading.as_deref() == Some(id.as_str()) {
                        this.browse.browse_detail_loading = None;
                    }
                    return;
                }
                if let Some(mut fresh) = fresh_for_update
                    && let Some(existing) =
                        this.browse.browse_items.iter_mut().find(|item| item.id == fresh.id)
                {
                    if fresh.creator_name.is_none() {
                        fresh.creator_name = existing.creator_name.clone();
                    }
                    *existing = fresh;
                }
                if let Some(blocks) = blocks_for_update {
                    this.browse.browse_blocks = blocks;
                }
                for url in &images_for_update {
                    this.cache_description_image(url);
                }
                this.browse.browse_detail_loading = None;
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
                    if this.browse.browse_generation != generation
                        || this.browse.browse_open.as_deref() != Some(id.as_str())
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
            self.browse.browse_images.insert(url.to_owned(), path);
        }
    }

    pub(in crate::ui) fn refresh_browse_caches(&mut self) {
        self.browse.browse_updates.clear();
        let times = workshop::installed_times();
        for item in self.browse.browse_stream.iter().chain(self.browse.browse_items.iter()) {
            if let Some(path) = workshop::display_thumbnail(&item.id) {
                self.browse.browse_previews.insert(item.id.clone(), path);
            }
            let installed = self.workshop_installed(&item.id);
            if installed && self.workshop_updated(item, &times) {
                self.browse.browse_updates.insert(item.id.clone());
            }
        }
    }

    fn start_creator_lookup(&mut self, cx: &mut Context<Self>) {
        let generation = self.browse.browse_generation;
        let mut ids: Vec<String> = self
            .browse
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
                for item in &mut this.browse.browse_items {
                    if item.creator_name.is_none()
                        && let Some((_, Some(name))) =
                            names.iter().find(|(id, _)| id == &item.creator)
                    {
                        item.creator_name = Some(name.clone());
                        changed = true;
                    }
                }
                if changed {
                    if this.browse.browse_generation == generation && this.browse.browse_page == 1 {
                        workshop::save_browse_page(
                            &this.browse.browse_stream_key,
                            1,
                            &this.browse.browse_items,
                            this.browse.browse_total,
                        );
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(in crate::ui) fn schedule_browse_search(&mut self, cx: &mut Context<Self>) {
        self.browse.browse_search_seq = self.browse.browse_search_seq.wrapping_add(1);
        let seq = self.browse.browse_search_seq;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(350)).await;
            let _ = this.update(cx, |this, cx| {
                if this.browse.browse_search_seq == seq
                    && this.shell.screen == Screen::Browse
                    && this.browse.browse_query != this.browse.browse_last_fetched
                {
                    this.browse.browse_page = 1;
                    this.fetch_browse(cx);
                }
            });
        })
        .detach();
    }

    fn browse_tags(&self) -> Vec<String> {
        let mut tags = Vec::new();
        if self.browse.browse_filters.categories.len() == 1 {
            tags.push(self.browse.browse_filters.categories[0].to_owned());
        }
        if let Some(build) = self.browse.browse_filters.build {
            tags.push(build.to_owned());
        }
        tags
    }

    pub(in crate::ui) fn fetch_browse(&mut self, cx: &mut Context<Self>) {
        self.browse.browse_last_fetched = self.browse.browse_query.clone();
        self.browse.browse_generation = self.browse.browse_generation.wrapping_add(1);
        let generation = self.browse.browse_generation;
        if let Some(id) = workshop::parse_id(&self.browse.browse_query) {
            self.browse.browse_loading = true;
            cx.notify();
            cx.spawn(async move |this, cx| {
                let job = cx
                    .background_executor()
                    .spawn(async move { workshop::details(std::slice::from_ref(&id)) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.browse.browse_generation != generation {
                        return;
                    }
                    this.browse.browse_loading = false;
                    match job {
                        Ok(items) if !items.is_empty() => {
                            let count = items.len();
                            this.browse.browse_items = items;
                            this.browse.browse_total = count as u64;
                            this.refresh_browse_caches();
                            this.mods.grid_generation += 1;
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

        let query = self.browse.browse_query.clone();
        let sort = self.browse.browse_sort;
        let page = self.browse.browse_page;
        let tags = self.browse_tags();
        let days = self.browse.browse_filters.days;
        let key = format!("{query}|{sort:?}|{tags:?}|{days:?}");
        if self.browse.browse_stream_key != key {
            self.browse.browse_stream.clear();
            self.browse.browse_stream_page = 1;
            self.browse.browse_stream_first = 1;
            self.browse.browse_stream_key = key.clone();
        }
        if page < self.browse.browse_stream_first {
            self.browse.browse_stream.clear();
            self.browse.browse_stream_first = page;
            self.browse.browse_stream_page = page;
        }
        let start =
            usize::try_from(page - self.browse.browse_stream_first).unwrap_or(0) * BROWSE_PAGE;
        if start + BROWSE_PAGE <= self.browse.browse_stream.len() {
            self.browse.browse_items =
                self.browse.browse_stream[start..start + BROWSE_PAGE].to_vec();
            self.browse.browse_loading = false;
            self.refresh_browse_caches();
            self.mods.grid_generation += 1;
            self.load_previews(cx);
            self.start_creator_lookup(cx);
            self.prefetch_browse(cx);
            cx.notify();
            return;
        }
        if page == 1
            && let Some(cache) = workshop::load_browse_page(&key, 1)
        {
            self.browse.browse_items = cache.items.clone();
            self.browse.browse_total = cache.total;
            self.browse.browse_stream = cache.items;
            self.browse.browse_stream_page = 2;
            self.browse.browse_stream_first = 1;
            self.browse.browse_loading = false;
            self.refresh_browse_caches();
            self.mods.grid_generation += 1;
            self.prefetch_browse(cx);
            cx.notify();
            return;
        }
        let save_key = key.clone();
        let page_key = key.clone();
        let stream = self.browse.browse_stream.clone();
        let first = self.browse.browse_stream_first;
        let stream_page = self.browse.browse_stream_page;
        let total_hint = self.browse.browse_total;
        self.browse.browse_loading = true;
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
                if this.browse.browse_generation != generation {
                    return;
                }
                this.browse.browse_loading = false;
                match job {
                    Ok((items, stream, next, total, first)) => {
                        this.browse.browse_items = items;
                        this.browse.browse_stream = stream;
                        this.browse.browse_stream_page = next;
                        this.browse.browse_stream_first = first;
                        this.browse.browse_total = total;
                        this.refresh_browse_caches();
                        this.mods.grid_generation += 1;
                        if this.browse.browse_page == 1 && save_key == this.browse.browse_stream_key
                        {
                            workshop::save_browse_page(
                                &save_key,
                                1,
                                &this.browse.browse_items,
                                total,
                            );
                        }
                        let kept = this
                            .browse
                            .browse_items
                            .iter()
                            .filter(|item| this.browse_keeps(item))
                            .count();
                        if kept == 0
                            && this.browse.browse_page < 3
                            && this.has_local_filters()
                            && !this.browse.browse_items.is_empty()
                        {
                            this.browse.browse_page += 1;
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
        if self.browse.browse_prefetching
            || self.browse.browse_loading
            || self.browse.browse_stream.is_empty()
        {
            return;
        }
        if false && std::env::var_os("KNOX_NO_DIALOGS").is_some() {
            return;
        }
        let query = self.browse.browse_query.clone();
        let sort = self.browse.browse_sort;
        let tags = self.browse_tags();
        let days = self.browse.browse_filters.days;
        let key = format!("{query}|{sort:?}|{tags:?}|{days:?}");
        if self.browse.browse_stream_key != key {
            return;
        }
        let page = self.browse.browse_page.max(1);
        let first = self.browse.browse_stream_first;
        let next = self.browse.browse_stream_page.max(1);
        if page < first {
            return;
        }
        let total_pages = if self.browse.browse_total > 0 {
            self.browse.browse_total.div_ceil(BROWSE_PAGE as u64).min(u64::from(u32::MAX)) as u32
        } else {
            0
        };
        let Some((from, to)) = prefetch_window(page, next, total_pages) else {
            return;
        };
        let page_key = key.clone();
        self.browse.browse_prefetching = true;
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
                this.browse.browse_prefetching = false;
                let (items, next_page, failed) = job;
                if this.browse.browse_stream_key == key
                    && this.browse.browse_stream_first == first
                    && this.browse.browse_stream_page == next
                    && !this.browse.browse_loading
                {
                    if !items.is_empty() {
                        this.browse.browse_stream.extend(items);
                        this.browse.browse_stream_page = next_page;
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
