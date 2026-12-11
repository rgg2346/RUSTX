(() => {
    if (location.origin !== "https://x.com") return;

    const images = 'img[src^="https://pbs.twimg.com/media/"]';
    const feedPhoto = 'article a[aria-label="Image"]';
    const viewer = '#layers, [role="dialog"], [aria-modal="true"]';
    const rewrites = new WeakMap();

    function photoURL(source) {
        if (!source || !/^https:\/\/pbs\.twimg\.com\/media\/[\w-]+(?:\?|$)/.test(source)) {
            return null;
        }
        return new URL(source);
    }

    function renditions(source, mode) {
        const url = photoURL(source);
        if (!url) return [];

        if (mode === "preview") {
            const size = url.searchParams.get("name") ?? "medium";
            const dimensions = /^(\d+)x(\d+)$/.exec(size);
            if (!/^(medium|large|orig)$/.test(size) &&
                !(dimensions && Math.max(Number(dimensions[1]), Number(dimensions[2])) > 680)) {
                return [];
            }
            url.searchParams.set("name", "small");
            return [url.href];
        }

        if (url.searchParams.get("name") === "orig") return [];
        url.searchParams.set("name", "orig");
        const formats = url.searchParams.get("format") === "png" ? ["png", "jpg"] : ["jpg", "png"];
        return formats.map(format => {
            url.searchParams.set("format", format);
            return url.href;
        });
    }

    function applySource(image, state, source) {
        const previousSource = photoURL(image.getAttribute("src"));
        const box = image.closest(feedPhoto) ?? image.parentElement;

        // X also paints some photos as a background beside the accessible image.
        const backgrounds = box?.querySelectorAll('[style*="pbs.twimg.com/media/"]') ?? [];
        for (const layer of backgrounds) {
            const background = /^url\(["']?([^"')]+)["']?\)$/.exec(layer.style.backgroundImage);
            if (background && previousSource && photoURL(background[1])?.pathname === previousSource.pathname) {
                layer.style.backgroundImage = `url("${source}")`;
            }
        }

        state.applied = source;
        state.appliedSet = state.originalSet === null ? null :
            source === state.original ? state.originalSet : source;
        if (image.getAttribute("srcset") !== state.appliedSet) {
            if (state.appliedSet === null) image.removeAttribute("srcset");
            else image.setAttribute("srcset", state.appliedSet);
        }
        if (image.getAttribute("src") !== source) image.setAttribute("src", source);
    }

    function update(image, route) {
        const existing = rewrites.get(image);
        const isFeedPhoto = image.closest(feedPhoto) && !image.closest(viewer);
        let mode;
        if (isFeedPhoto && (route === "home" || (route === "photo" && existing?.mode === "preview"))) {
            mode = "preview";
        } else if (route === "photo" && image.closest(viewer) && !image.closest("article")) {
            mode = "original";
        }
        if ((!mode && !existing) || image.closest("picture")) return;

        const source = image.getAttribute("src");
        if (!photoURL(source)) {
            rewrites.delete(image);
            return;
        }
        const sourceSet = image.getAttribute("srcset");
        if (existing && existing.mode === mode && existing.applied === source && existing.appliedSet === sourceSet) {
            return;
        }

        const original = existing?.applied === source ? existing.original : source;
        const originalSet = existing?.appliedSet === sourceSet ? existing.originalSet : sourceSet;
        const candidates = mode ? renditions(original, mode) : [];
        if (candidates.length === 0 && !existing) return;

        const state = { mode, original, originalSet, candidates };
        if (mode) rewrites.set(image, state);
        else rewrites.delete(image);
        applySource(image, state, candidates.shift() ?? original);
    }

    document.addEventListener("error", event => {
        const image = event.target;
        const state = rewrites.get(image);
        if (state && state.applied !== state.original && image.getAttribute("src") === state.applied) {
            applySource(image, state, state.candidates.shift() ?? state.original);
        }
    }, true);

    let lastPath;
    function refresh(records = []) {
        const path = location.pathname;
        const route = /^\/home\/?$/.test(path) ? "home" :
            /\/status\/\d+\/photo\/\d+\/?$/.test(path) ? "photo" : undefined;
        if (path !== lastPath) {
            lastPath = path;
            document.querySelectorAll(images).forEach(image => update(image, route));
            return;
        }
        if (!route) return;

        const changed = new Set();
        for (const record of records) {
            if (record.type === "attributes") {
                if (record.target.matches(images) || rewrites.has(record.target)) changed.add(record.target);
                continue;
            }
            for (const node of record.addedNodes) {
                if (node.nodeType !== Node.ELEMENT_NODE) continue;
                if (node.matches(images)) changed.add(node);
                node.querySelectorAll(images).forEach(image => changed.add(image));
            }
        }
        changed.forEach(image => {
            if (image.isConnected) update(image, route);
        });
    }

    new MutationObserver(refresh).observe(document, {
        subtree: true,
        childList: true,
        attributes: true,
        attributeFilter: ["src", "srcset"],
    });
    addEventListener("popstate", () => refresh());
    addEventListener("pageshow", () => refresh());
    refresh();
})();
