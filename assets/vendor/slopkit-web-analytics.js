// @slopkit/web-analytics 0.1.1, the IIFE build (dist/sdk.js) of
// slopkit/analytics packages/web-analytics at 28cda1e.
// Vendored so the hub serves it from its own assets. Rebuild with
// `bun run build` in that package and copy dist/sdk.js here.
(() => {
  // ../analytics/dist/index.js
  function authorizationHeader(writeKey) {
    if (!writeKey)
      return {};
    return { authorization: `Basic ${btoa(`${writeKey}:`)}` };
  }
  var encoder = new TextEncoder;
  function jsonByteLength(value) {
    return encoder.encode(JSON.stringify(value)).length;
  }
  function packChunks(items, maxBytes, envelope) {
    const chunks = [];
    let current = [];
    for (const item of items) {
      const next = [...current, item];
      if (jsonByteLength(envelope(next)) <= maxBytes) {
        current = next;
        continue;
      }
      if (current.length > 0)
        chunks.push(current);
      current = [item];
    }
    if (current.length > 0)
      chunks.push(current);
    return chunks;
  }
  function bindPageLifecycle(flushQuiet) {
    if (typeof document === "undefined" || typeof window === "undefined") {
      return () => {};
    }
    const onHide = () => {
      if (document.visibilityState === "hidden")
        flushQuiet();
    };
    document.addEventListener("visibilitychange", onHide);
    window.addEventListener("pagehide", flushQuiet);
    return () => {
      document.removeEventListener("visibilitychange", onHide);
      window.removeEventListener("pagehide", flushQuiet);
    };
  }
  var SINGLE_ITEM_MAX_BYTES = 32768;
  var EVENT_BATCH_MAX_BYTES = 4194304;
  var METRIC_BATCH_MAX_BYTES = 32768;
  function trimHost(host) {
    return host.replace(/\/+$/, "");
  }
  function createAnalytics(opts) {
    const host = trimHost(opts.host);
    const fetchImpl = opts.fetchImpl ?? fetch;
    const flushIntervalMs = opts.flushIntervalMs ?? 1000;
    const keepalive = typeof document !== "undefined";
    let queue = [];
    function enqueue(kind, body) {
      if (kind === "metric" && (typeof body.value !== "number" || !Number.isFinite(body.value))) {
        return;
      }
      if (kind === "event") {
        const hasIdentity = Boolean(body.userId) || Boolean(body.anonymousId);
        if (!hasIdentity)
          return;
        if (body.type === "track" && (typeof body.event !== "string" || body.event.trim() === "")) {
          return;
        }
      }
      const next = { ...body };
      if (!next.messageId)
        next.messageId = crypto.randomUUID();
      if (kind === "event" && !next.timestamp)
        next.timestamp = new Date().toISOString();
      if (kind === "metric" && !next.time)
        next.time = new Date().toISOString();
      if (jsonByteLength(next) > SINGLE_ITEM_MAX_BYTES)
        return;
      if (kind === "metric" && jsonByteLength({ metrics: [next] }) > METRIC_BATCH_MAX_BYTES)
        return;
      queue.push({ kind, body: next });
    }
    function eventMethod(type) {
      return (body) => enqueue("event", { ...body, type });
    }
    let flush;
    const flushQuiet = () => {
      flush().catch(() => {});
    };
    async function post(path, body) {
      const headers = {
        "content-type": "application/json",
        ...authorizationHeader(opts.writeKey)
      };
      return fetchImpl(`${host}${path}`, {
        method: "POST",
        headers,
        body: JSON.stringify(body),
        keepalive
      });
    }
    function retriable(status) {
      return status >= 500;
    }
    async function postChunk(path, body, items, failed) {
      try {
        const res = await post(path, body);
        if (res.ok)
          return null;
        if (retriable(res.status))
          failed.push(...items);
        return new Error(`${path} ${res.status}`);
      } catch (err) {
        failed.push(...items);
        return err instanceof Error ? err : new Error(String(err));
      }
    }
    let tail = Promise.resolve();
    function runFlush() {
      const run = tail.then(() => flushOnce());
      tail = run.catch(() => {});
      return run;
    }
    flush = runFlush;
    let timer;
    if (flushIntervalMs > 0) {
      timer = setInterval(flushQuiet, flushIntervalMs);
      timer.unref?.();
    }
    const unbindPage = bindPageLifecycle(flushQuiet);
    function close() {
      if (timer)
        clearInterval(timer);
      unbindPage();
    }
    async function flushOnce() {
      if (queue.length === 0)
        return;
      const snapshot = queue;
      queue = [];
      const events = snapshot.filter((i) => i.kind === "event");
      const metrics = snapshot.filter((i) => i.kind === "metric");
      const eventChunks = packChunks(events, EVENT_BATCH_MAX_BYTES, (batch) => ({ batch: batch.map((i) => i.body) }));
      const metricChunks = packChunks(metrics, METRIC_BATCH_MAX_BYTES, (batch) => ({ metrics: batch.map((i) => i.body) }));
      const failed = [];
      const errors = await Promise.all([
        ...eventChunks.map((chunk) => postChunk("/v1/batch", { batch: chunk.map((i) => i.body) }, chunk, failed)),
        ...metricChunks.map((chunk) => postChunk("/v1/metrics", { metrics: chunk.map((i) => i.body) }, chunk, failed))
      ]);
      if (failed.length > 0)
        queue = [...failed, ...queue];
      const first = errors.find((e) => e);
      if (first)
        throw first;
    }
    return {
      events: {
        track: eventMethod("track"),
        identify: eventMethod("identify"),
        page: eventMethod("page"),
        screen: eventMethod("screen"),
        group: eventMethod("group"),
        alias: eventMethod("alias")
      },
      metrics: {
        record(name, value, recordOpts) {
          enqueue("metric", { name, value, ...recordOpts });
        },
        recordMany(points) {
          for (const point of points)
            enqueue("metric", { ...point });
        }
      },
      flush,
      close
    };
  }

  // src/client.ts
  function decorate(client, identity) {
    const events = {};
    for (const name of Object.keys(client.events)) {
      const method = client.events[name];
      events[name] = (body) => {
        identity.touchSession();
        if (name === "identify" && body.userId) {
          identity.identify(body.userId);
        }
        method({
          ...body,
          anonymousId: body.anonymousId ?? identity.anonymousId,
          ...body.userId || identity.userId ? { userId: body.userId ?? identity.userId } : {},
          context: { ...identity.eventContext(), ...body.context }
        });
      };
    }
    const metrics = {
      record(name, value, opts) {
        identity.touchSession();
        const attributes = {
          ...identity.metricAttributes(),
          ...opts?.attributes,
          anonymousId: identity.anonymousId,
          ...identity.userId ? { userId: identity.userId } : {}
        };
        client.metrics.record(name, value, { ...opts, attributes });
      },
      recordMany(points) {
        identity.touchSession();
        client.metrics.recordMany(points.map((point) => ({
          ...point,
          attributes: {
            ...identity.metricAttributes(),
            ...point.attributes,
            anonymousId: identity.anonymousId,
            ...identity.userId ? { userId: identity.userId } : {}
          }
        })));
      }
    };
    return { ...client, events, metrics };
  }

  // src/host.ts
  var scriptOrigin;
  function captureScriptOrigin(src) {
    if (!src)
      return;
    const base = typeof location === "undefined" ? undefined : location.href;
    scriptOrigin = new URL(src, base).origin;
  }
  function resolveHost(explicit) {
    if (explicit)
      return explicit.replace(/\/+$/, "");
    if (scriptOrigin)
      return scriptOrigin;
    throw new Error("host required");
  }
  // package.json
  var package_default = {
    name: "@slopkit/web-analytics",
    version: "0.1.0",
    description: "Browser analytics that wraps @slopkit/analytics",
    type: "module",
    license: "EUPL-1.2",
    files: ["dist"],
    exports: {
      ".": {
        types: "./dist/index.d.ts",
        import: "./dist/index.js",
        default: "./dist/index.js"
      }
    },
    scripts: {
      build: "rm -rf dist && bun build src/index.ts --outfile dist/index.js --target=browser --format=esm --quiet && bun build src/iife.ts --outfile dist/sdk.js --target=browser --format=iife --quiet && bun x tsc -p tsconfig.json",
      prepack: "bun run build"
    },
    engines: { node: ">=18" },
    publishConfig: {
      access: "public",
      registry: "https://gitlab.techtailors.net/api/v4/projects/slopkit%2Fanalytics/packages/npm/"
    },
    dependencies: {
      "@slopkit/analytics": "workspace:*"
    },
    devDependencies: {
      typescript: "^5.9.2"
    }
  };

  // src/cookies.ts
  function available() {
    return typeof document !== "undefined";
  }
  function readCookie(name) {
    if (!available())
      return;
    try {
      const prefix = `${encodeURIComponent(name)}=`;
      const part = document.cookie.split(";").map((cookie) => cookie.trim()).find((cookie) => cookie.startsWith(prefix));
      if (!part)
        return;
      return decodeURIComponent(part.slice(prefix.length));
    } catch {
      return;
    }
  }
  function writeCookie(name, value, options) {
    if (!available())
      return { ok: false };
    let cookie = `${encodeURIComponent(name)}=${encodeURIComponent(value)}; Path=/; SameSite=Lax; Max-Age=${options.maxAge}`;
    if (typeof location !== "undefined" && location.protocol === "https:") {
      cookie += "; Secure";
    }
    try {
      document.cookie = cookie;
      return { ok: readCookie(name) === value };
    } catch {
      return { ok: false };
    }
  }

  // src/identity.ts
  var ANONYMOUS_COOKIE = "sk_anonymous_id";
  var USER_COOKIE = "sk_user_id";
  var SESSION_COOKIE = "sk_session_started";
  var YEAR = 31536000;
  var SESSION_MAX_AGE = 1800;
  var SESSION_WINDOW = SESSION_MAX_AGE * 1000;
  function uuid() {
    if (typeof crypto !== "undefined" && crypto.randomUUID) {
      return crypto.randomUUID();
    }
    return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (char) => {
      const random = Math.random() * 16;
      const value = char === "x" ? random : random & 3 | 8;
      return Math.floor(value).toString(16);
    });
  }
  function pageContext() {
    if (typeof location === "undefined" || typeof document === "undefined") {
      return {};
    }
    const url = new URL(location.href);
    const campaign = {};
    for (const key of [
      "utm_source",
      "utm_medium",
      "utm_campaign",
      "utm_term",
      "utm_content"
    ]) {
      const value = url.searchParams.get(key);
      if (value)
        campaign[key] = value;
    }
    return {
      page: {
        path: url.pathname,
        url: url.href,
        search: url.search,
        title: document.title,
        referrer: document.referrer
      },
      ...Object.keys(campaign).length > 0 ? { campaign } : {},
      userAgent: typeof navigator === "undefined" ? undefined : navigator.userAgent,
      locale: typeof navigator === "undefined" ? undefined : navigator.language,
      timezone: Intl.DateTimeFormat().resolvedOptions().timeZone,
      screen: typeof window === "undefined" ? undefined : {
        width: window.screen.width,
        height: window.screen.height,
        density: window.devicePixelRatio
      },
      library: { name: "@slopkit/web-analytics", version: package_default.version }
    };
  }
  function createIdentity() {
    const storedAnonymousId = readCookie(ANONYMOUS_COOKIE);
    const anonymousId = storedAnonymousId ?? uuid();
    const anonymousWrite = storedAnonymousId ? { ok: true } : writeCookie(ANONYMOUS_COOKIE, anonymousId, { maxAge: YEAR });
    const ephemeral = !anonymousWrite.ok;
    const now = Date.now();
    const storedSession = Number(readCookie(SESSION_COOKIE));
    let sessionStarted = Number.isFinite(storedSession) && now - storedSession <= SESSION_WINDOW ? storedSession : now;
    writeCookie(SESSION_COOKIE, String(sessionStarted), { maxAge: SESSION_MAX_AGE });
    let userId = readCookie(USER_COOKIE);
    const identity = {
      anonymousId,
      get userId() {
        return userId;
      },
      get sessionStarted() {
        return sessionStarted;
      },
      ephemeral,
      touchSession() {
        const now = Date.now();
        const rawStoredSession = readCookie(SESSION_COOKIE);
        const storedSession = Number(rawStoredSession);
        if (!rawStoredSession || !Number.isFinite(storedSession) || now - storedSession > SESSION_WINDOW || now - sessionStarted > SESSION_WINDOW) {
          sessionStarted = now;
        } else {
          sessionStarted = storedSession;
        }
        writeCookie(SESSION_COOKIE, String(sessionStarted), { maxAge: SESSION_MAX_AGE });
      },
      identify(nextUserId) {
        identity.setUserId(nextUserId);
      },
      setUserId(nextUserId) {
        userId = nextUserId;
        writeCookie(USER_COOKIE, nextUserId, { maxAge: YEAR });
      },
      eventContext() {
        return {
          ...pageContext(),
          ...ephemeral ? { anonymousIdScope: "page" } : {}
        };
      },
      metricAttributes() {
        return {
          anonymousId,
          path: typeof location === "undefined" ? undefined : new URL(location.href).pathname,
          ...userId ? { userId } : {},
          ...ephemeral ? { anonymousIdScope: "page" } : {}
        };
      }
    };
    return identity;
  }

  // src/instrument/page.ts
  var pageStartedAt = 0;
  function pageStartedAtMs() {
    return pageStartedAt;
  }
  function bindPage(client, onPage) {
    if (typeof document === "undefined" || typeof window === "undefined" || typeof location === "undefined" || typeof history === "undefined") {
      return () => {};
    }
    let active = true;
    const firePage = () => {
      if (!active)
        return;
      const url = new URL(location.href);
      client.events.page({
        properties: {
          path: url.pathname,
          title: document.title,
          url: url.href,
          referrer: document.referrer,
          search: url.search
        }
      });
      pageStartedAt = Date.now();
      onPage();
    };
    const originalPushState = history.pushState;
    const originalReplaceState = history.replaceState;
    const onPopState = () => firePage();
    const onHashChange = () => firePage();
    history.pushState = function(...args) {
      const result = Reflect.apply(originalPushState, history, args);
      firePage();
      return result;
    };
    history.replaceState = function(...args) {
      const result = Reflect.apply(originalReplaceState, history, args);
      firePage();
      return result;
    };
    window.addEventListener("popstate", onPopState);
    window.addEventListener("hashchange", onHashChange);
    queueMicrotask(firePage);
    return () => {
      active = false;
      history.pushState = originalPushState;
      history.replaceState = originalReplaceState;
      window.removeEventListener("popstate", onPopState);
      window.removeEventListener("hashchange", onHashChange);
    };
  }

  // src/instrument/vitals.ts
  var vitalTypes = [
    "largest-contentful-paint",
    "event",
    "layout-shift",
    "paint",
    "navigation"
  ];
  function bindVitals(client) {
    if (typeof PerformanceObserver === "undefined")
      return () => {};
    const seen = new Set;
    let active = true;
    const observer = new PerformanceObserver((list) => {
      if (!active)
        return;
      for (const entry of list.getEntries()) {
        try {
          let name;
          let value;
          let unit = "ms";
          if (entry.entryType === "largest-contentful-paint") {
            name = "web.vital.lcp";
            value = entry.startTime;
          } else if (entry.entryType === "event") {
            name = "web.vital.inp";
            value = entry.duration;
          } else if (entry.entryType === "layout-shift") {
            name = "web.vital.cls";
            value = entry.value;
            unit = "1";
          } else if (entry.entryType === "paint" && entry.name === "first-contentful-paint") {
            name = "web.vital.fcp";
            value = entry.startTime;
          } else if (entry.entryType === "navigation") {
            name = "web.vital.ttfb";
            value = entry.responseStart;
          }
          if (name && value !== undefined && !seen.has(name)) {
            seen.add(name);
            client.metrics.record(name, value, { unit });
          }
        } catch {}
      }
    });
    for (const type of vitalTypes) {
      try {
        observer.observe({ type, buffered: true });
      } catch {}
    }
    return () => {
      active = false;
      try {
        observer.disconnect();
      } catch {}
    };
  }

  // src/instrument/navigation.ts
  function bindNavigation(client) {
    if (typeof window === "undefined")
      return () => {};
    let active = true;
    const onLoad = () => {
      try {
        if (!active)
          return;
        const entry = performance.getEntriesByType("navigation")[0];
        const value = entry?.duration ?? entry?.loadEventEnd;
        if (value !== undefined) {
          client.metrics.record("web.navigation.duration", value, { unit: "ms" });
        }
      } catch {}
    };
    window.addEventListener("load", onLoad);
    return () => {
      active = false;
      window.removeEventListener("load", onLoad);
    };
  }

  // src/instrument/scroll.ts
  function bindScroll(client, onReset) {
    if (typeof window === "undefined" || typeof document === "undefined") {
      return () => {};
    }
    let active = true;
    let steps = new Set;
    const reset = () => {
      steps = new Set;
    };
    onReset?.(reset);
    const onScroll = () => {
      try {
        if (!active)
          return;
        const height = document.documentElement.scrollHeight;
        if (height <= 0)
          return;
        const percent = Math.max(0, Math.min(100, Math.round((window.scrollY + window.innerHeight) / height * 100)));
        const step = Math.floor(percent / 5) * 5;
        if (step <= 0 || steps.has(step))
          return;
        steps.add(step);
        client.metrics.record("web.scroll.depth", performance.now(), {
          unit: "ms",
          attributes: { percent: step }
        });
      } catch {}
    };
    window.addEventListener("scroll", onScroll);
    return () => {
      active = false;
      window.removeEventListener("scroll", onScroll);
    };
  }

  // src/instrument/engagement.ts
  function bindEngagement(client, onReset) {
    if (typeof document === "undefined" || typeof window === "undefined") {
      return () => {};
    }
    let active = true;
    let visibleAt = Date.now();
    const reset = () => {
      visibleAt = document.visibilityState === "visible" ? Date.now() : undefined;
    };
    onReset?.(reset);
    const record = () => {
      try {
        if (!active || visibleAt === undefined)
          return;
        client.metrics.record("web.engagement.ms", Math.max(0, Date.now() - visibleAt), {
          unit: "ms"
        });
        visibleAt = undefined;
      } catch {}
    };
    const onVisibilityChange = () => {
      try {
        if (document.visibilityState === "hidden")
          record();
        else if (visibleAt === undefined)
          visibleAt = Date.now();
      } catch {}
    };
    const onPageHide = () => record();
    document.addEventListener("visibilitychange", onVisibilityChange);
    window.addEventListener("pagehide", onPageHide);
    return () => {
      active = false;
      document.removeEventListener("visibilitychange", onVisibilityChange);
      window.removeEventListener("pagehide", onPageHide);
    };
  }

  // src/instrument/forms.ts
  function bindForms(client) {
    if (typeof document === "undefined")
      return () => {};
    let active = true;
    const onSubmit = (event) => {
      try {
        if (!active)
          return;
        const target = event.target;
        if (typeof HTMLFormElement === "undefined" || !(target instanceof HTMLFormElement)) {
          return;
        }
        client.events.track({
          event: "Form Submitted",
          properties: {
            id: target.id,
            name: target.name,
            action: target.action,
            method: target.method
          }
        });
      } catch {}
    };
    document.addEventListener("submit", onSubmit, true);
    return () => {
      active = false;
      document.removeEventListener("submit", onSubmit, true);
    };
  }

  // src/instrument/errors.ts
  function truncateStack(stack) {
    return typeof stack === "string" ? stack.slice(0, 1024) : undefined;
  }
  function bindErrors(client) {
    if (typeof window === "undefined")
      return () => {};
    let active = true;
    const onError = (event) => {
      try {
        if (!active)
          return;
        client.events.track({
          event: "JS Error",
          properties: {
            message: event.message,
            filename: event.filename,
            lineno: event.lineno,
            colno: event.colno,
            stack: truncateStack(event.error?.stack),
            kind: "error"
          }
        });
      } catch {}
    };
    const onUnhandledRejection = (event) => {
      try {
        if (!active)
          return;
        const reason = event.reason;
        client.events.track({
          event: "JS Error",
          properties: {
            message: String(reason),
            stack: truncateStack(reason && typeof reason === "object" ? reason.stack : undefined),
            kind: "unhandledrejection"
          }
        });
      } catch {}
    };
    window.addEventListener("error", onError);
    window.addEventListener("unhandledrejection", onUnhandledRejection);
    return () => {
      active = false;
      window.removeEventListener("error", onError);
      window.removeEventListener("unhandledrejection", onUnhandledRejection);
    };
  }

  // src/instrument/dom-path.ts
  function childIndex(element) {
    const parent = element.parentElement;
    if (!parent)
      return 0;
    return Array.from(parent.children).indexOf(element);
  }
  function buildDomPath(element) {
    const path = [];
    let current = element;
    while (current && path.length < 32) {
      path.unshift({
        tag: current.tagName.toLowerCase(),
        id: current.id || null,
        class: Array.from(current.classList),
        index: childIndex(current)
      });
      current = current.parentElement;
    }
    return path;
  }
  var encoder2 = new TextEncoder;
  function jsonByteLength2(value) {
    return encoder2.encode(JSON.stringify(value)).length;
  }
  function capClassTokens(tokens) {
    return tokens.slice(0, 8).map((token) => Array.from(token).slice(0, 64).join(""));
  }
  function capClassName(className) {
    return capClassTokens(className.split(/\s+/).filter(Boolean)).join(" ");
  }
  function shortenField(body, field) {
    if (jsonByteLength2(body) <= SINGLE_ITEM_MAX_BYTES)
      return;
    const characters = Array.from(body.properties[field]);
    let low = 0;
    let high = characters.length;
    while (low < high) {
      const length = Math.ceil((low + high) / 2);
      body.properties[field] = characters.slice(0, length).join("");
      if (jsonByteLength2(body) <= SINGLE_ITEM_MAX_BYTES)
        low = length;
      else
        high = length - 1;
    }
    body.properties[field] = characters.slice(0, low).join("");
  }
  function fitClickEvent(body) {
    const properties = body.properties;
    properties.class = capClassName(properties.class);
    for (const step of properties.domPath) {
      step.class = capClassTokens(step.class);
    }
    if (jsonByteLength2(body) <= SINGLE_ITEM_MAX_BYTES)
      return body;
    for (let index = 0;index < properties.domPath.length - 1; index += 1) {
      properties.domPath[index].class = [];
      if (jsonByteLength2(body) <= SINGLE_ITEM_MAX_BYTES)
        return body;
    }
    while (properties.domPath.length > 1 && jsonByteLength2(body) > SINGLE_ITEM_MAX_BYTES) {
      properties.domPath.shift();
    }
    if (jsonByteLength2(body) <= SINGLE_ITEM_MAX_BYTES)
      return body;
    shortenField(body, "text");
    shortenField(body, "href");
    return jsonByteLength2(body) <= SINGLE_ITEM_MAX_BYTES ? body : null;
  }

  // src/instrument/clicks.ts
  function isElement(target) {
    return Boolean(target && typeof target.tagName === "string");
  }
  function textFor(element) {
    const tag = element.tagName.toLowerCase();
    if (tag === "input" || tag === "textarea" || tag === "select")
      return "";
    const innerText = element.innerText;
    if (typeof innerText === "string") {
      return Array.from(innerText).slice(0, 256).join("");
    }
    let text = "";
    const visit = (node) => {
      if (Array.from(text).length >= 256)
        return;
      if (node.nodeType === 3) {
        text += node.textContent ?? "";
        return;
      }
      if (node.nodeType !== 1)
        return;
      const child = node;
      const style = child.getAttribute("style") ?? "";
      const computed = typeof getComputedStyle === "undefined" ? undefined : getComputedStyle(child);
      if (child.hasAttribute("hidden") || child.getAttribute("aria-hidden") === "true" || computed?.display === "none" || computed?.visibility === "hidden" || /(?:^|;)\s*(?:display\s*:\s*none|visibility\s*:\s*hidden)\s*(?:;|$)/i.test(style)) {
        return;
      }
      for (const nested of child.childNodes)
        visit(nested);
    };
    for (const child of element.childNodes)
      visit(child);
    return Array.from(text).slice(0, 256).join("");
  }
  function buildClickProperties(target, meta) {
    const anchor = target.closest?.("a[href]");
    const href = anchor?.getAttribute("href") ?? "";
    let outbound = false;
    if (href && typeof location !== "undefined") {
      outbound = new URL(href, location.href).host !== location.host;
    }
    const now = meta.now ?? Date.now();
    return {
      tag: target.tagName.toLowerCase(),
      id: target.id || null,
      name: target.getAttribute("name"),
      class: target.className,
      text: textFor(target),
      href,
      path: typeof location === "undefined" ? "" : location.pathname,
      outbound,
      pageMs: now - meta.pageStartedAt,
      sessionMs: now - meta.sessionStarted,
      domPath: buildDomPath(target)
    };
  }
  function bindClicks(client, identity) {
    if (typeof document === "undefined")
      return () => {};
    let active = true;
    const onClick = (event) => {
      try {
        if (!active || !isElement(event.target))
          return;
        if (event.target.closest?.("input[type=password]"))
          return;
        identity.touchSession();
        const body = fitClickEvent({
          event: "Click",
          properties: buildClickProperties(event.target, {
            pageStartedAt: pageStartedAtMs(),
            sessionStarted: identity.sessionStarted
          }),
          anonymousId: identity.anonymousId,
          ...identity.userId ? { userId: identity.userId } : {},
          context: identity.eventContext(),
          messageId: crypto.randomUUID(),
          timestamp: new Date().toISOString(),
          type: "track"
        });
        if (!body)
          return;
        client.events.track(body);
      } catch {}
    };
    document.addEventListener("click", onClick, true);
    return () => {
      active = false;
      document.removeEventListener("click", onClick, true);
    };
  }

  // src/index.ts
  var off = () => {};
  var current;
  function init(writeKeyOrOpts) {
    if (current)
      return current;
    const opts = typeof writeKeyOrOpts === "string" ? { writeKey: writeKeyOrOpts } : writeKeyOrOpts;
    const host = resolveHost(opts.host);
    const identity = createIdentity();
    identity.touchSession();
    current = decorate(createAnalytics({
      host,
      writeKey: opts.writeKey,
      flushIntervalMs: opts.flushIntervalMs,
      fetchImpl: opts.fetchImpl
    }), identity);
    const on = (name) => opts.instruments?.[name] !== false;
    const client = current;
    let resetScroll = () => {};
    let resetEngagement = () => {};
    const unbindPage = on("page") ? bindPage(client, () => {
      identity.touchSession();
      resetScroll();
      resetEngagement();
    }) : off;
    const unbindVitals = on("vitals") ? bindVitals(client) : off;
    const unbindNavigation = on("navigation") ? bindNavigation(client) : off;
    const unbindScroll = on("scroll") ? bindScroll(client, (reset) => {
      resetScroll = reset;
    }) : off;
    const unbindEngagement = on("engagement") ? bindEngagement(client, (reset) => {
      resetEngagement = reset;
    }) : off;
    const unbindForms = on("forms") ? bindForms(client) : off;
    const unbindErrors = on("errors") ? bindErrors(client) : off;
    const unbindClicks = on("clicks") ? bindClicks(client, identity) : off;
    const innerClose = current.close;
    current.close = () => {
      if (current !== client)
        return;
      unbindPage();
      unbindVitals();
      unbindNavigation();
      unbindScroll();
      unbindEngagement();
      unbindForms();
      unbindErrors();
      unbindClicks();
      innerClose();
      current = undefined;
    };
    return current;
  }

  // src/iife.ts
  captureScriptOrigin(document.currentScript?.src);
  globalThis.slopkit = { init };
})();
