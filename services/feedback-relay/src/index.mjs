import { Github, GithubRejected, GithubRateLimited } from "./github.mjs";
import { feedback, reply } from "./validation.mjs";
import { HttpError, configuration, digestSecret, constantEqual, randomId, json, errorResponse,
  readJson, bearer, publicText, publicTitle, diagnosticText, MAX_REQUEST_BYTES, encoder } from "./security.mjs";

const PREFIX = { device: "设备适配", battery: "电量显示", dpi: "DPI 设置", other: "其他反馈" };
const PENDING = { status: "pending", retryAfter: 5 };
const HOUR = 60 * 60 * 1000;
const DAY = 24 * HOUR;
const MAX_ACTIVE_REQUESTS = 16;
const MAX_ACTIVE_PER_IP = 2;
const CAPTURE_DISPOSITION = 'attachment; filename="raw.jsonl"';
const ACTIVE_PREFIX = "active:";
const ACTIVE_SCAN_LIMIT = 250;
const LEGACY_SCAN_LIMIT = 250;
const RATE_SCAN_LIMIT = 500;
const RATE_SCAN_INTERVAL = 30 * 60 * 1000;

const activeKey = key => `${ACTIVE_PREFIX}${key}`;
const needsMaintenance = record => Boolean(record) && (
  ["uploading", "sending", "pending"].includes(record.state)
  || record.state === "prepared"
  || (record.state === "rejected" && record.attachments?.length)
);

export default {
  async fetch(request, env) {
    try {
      configuration(env);
      const url = new URL(request.url);
      if (url.pathname === "/health" && request.method === "GET") {
        return json({
          status: "ok",
          schema: 1,
          captureAttachments: true,
          replyDiagnostics: true,
          userRepliesInThread: true,
          replyAttachments: true,
        });
      }
      if (/^\/attachments\/[a-f0-9]{48}$/.test(url.pathname) && ["GET", "HEAD"].includes(request.method)) {
        const item = await env.ATTACHMENTS.get(url.pathname.slice(1));
        if (!item) throw new HttpError(404, "not_found", "Attachment not found.");
        const capture = item.httpMetadata?.contentDisposition === CAPTURE_DISPOSITION;
        const headers = new Headers({
          "Content-Type": capture ? "application/octet-stream" : item.httpMetadata?.contentType ?? "application/octet-stream",
          "Content-Length": String(item.size),
          "Content-Disposition": capture ? CAPTURE_DISPOSITION : "inline",
          "Cache-Control": "public, max-age=86400, immutable",
          "X-Content-Type-Options": "nosniff",
          "Content-Security-Policy": "default-src 'none'; sandbox",
          "Referrer-Policy": "no-referrer",
        });
        return new Response(request.method === "HEAD" ? null : item.body, { headers });
      }
      const declared = request.headers.get("Content-Length");
      if (declared !== null && (!/^\d+$/.test(declared) || Number(declared) > MAX_REQUEST_BYTES)) {
        throw new HttpError(413, "request_too_large", "Request is too large.");
      }
      if (!(url.pathname === "/feedback" && request.method === "POST")
        && !(/^\/feedback\/[1-9][0-9]{0,9}$/.test(url.pathname) && request.method === "GET")
        && !(/^\/feedback\/[1-9][0-9]{0,9}\/replies$/.test(url.pathname) && request.method === "POST")) {
        throw new HttpError(404, "not_found", "Endpoint not found.");
      }
      const ip = request.headers.get("CF-Connecting-IP");
      if (!ip) throw new HttpError(503, "client_address", "Client address is unavailable.", true);
      const forwarded = new Request(request);
      // This header is overwritten at the public boundary. Caller-supplied
      // proxy headers cannot choose a different rate-limit identity.
      forwarded.headers.set("X-Relay-Ip", await digestSecret(env.FEEDBACK_SECRET, "ip", ip));
      return await env.FEEDBACK.get(env.FEEDBACK.idFromName("coordinator-v1")).fetch(forwarded);
    } catch (error) { return errorResponse(error); }
  },
};

export class FeedbackCoordinator {
  constructor(state, env, dependencies = {}) {
    this.storage = state.storage;
    this.env = env;
    this.now = dependencies.now ?? Date.now;
    this.github = new Github(env.GITHUB_TOKEN, env.GITHUB_AUTHOR_LOGIN, dependencies.fetch ?? fetch, this.now);
    this.queues = new Map();
    this.activeByIp = new Map();
    this.activeRequests = 0;
    this.bodyBytes = 0;
  }

  exclusive(scope, action) {
    const result = (this.queues.get(scope) ?? Promise.resolve()).then(action, action);
    const settled = result.then(() => {}, () => {});
    this.queues.set(scope, settled);
    void settled.then(() => {
      if (this.queues.get(scope) === settled) this.queues.delete(scope);
    });
    return result;
  }

  admit(ip) {
    const count = this.activeByIp.get(ip) ?? 0;
    if (count >= MAX_ACTIVE_PER_IP) {
      throw new HttpError(429, "rate_limited", "Too many concurrent requests. Try again later.", true, 5);
    }
    if (this.activeRequests >= MAX_ACTIVE_REQUESTS) {
      throw new HttpError(503, "service_busy", "Feedback service is busy. Try again later.", true, 5);
    }
    this.activeRequests++;
    this.activeByIp.set(ip, count + 1);
    let bytes = 0;
    return {
      reserve: size => {
        if (this.bodyBytes + size > MAX_REQUEST_BYTES) {
          throw new HttpError(503, "service_busy", "Feedback service is busy. Try again later.", true, 5);
        }
        bytes += size;
        this.bodyBytes += size;
      },
      release: () => {
        this.bodyBytes -= bytes;
        this.activeRequests--;
        const remaining = this.activeByIp.get(ip) - 1;
        if (remaining) this.activeByIp.set(ip, remaining);
        else this.activeByIp.delete(ip);
      },
    };
  }

  async fetch(request) {
    let admission;
    try {
      configuration(this.env);
      const ip = request.headers.get("X-Relay-Ip");
      if (!/^[a-f0-9]{64}$/.test(ip ?? "")) throw new HttpError(403, "forbidden", "Invalid relay route.");
      admission = this.admit(ip);
      await this.limits([
        [`requests:${ip}`, 60, 10 * 60 * 1000],
        ["requests:global", 5000, DAY],
      ]);
      const url = new URL(request.url);
      if (request.method === "POST" && url.pathname === "/feedback") {
        const data = await feedback(await readJson(request, MAX_REQUEST_BYTES, 30_000, admission.reserve));
        return await this.exclusive(`request:${data.requestId}`, () => this.submit(data, ip));
      }
      const match = /^\/feedback\/([1-9][0-9]{0,9})(\/replies)?$/.exec(url.pathname);
      if (!match) throw new HttpError(404, "not_found", "Endpoint not found.");
      const number = Number(match[1]);
      const key = bearer(request);
      const owner = await digestSecret(this.env.FEEDBACK_SECRET, "reply-key", key);
      const stored = await this.storage.get(`issue:${number}`);
      if (!stored || !constantEqual(stored.owner, owner)) throw new HttpError(403, "forbidden", "This reply key does not match the feedback.");
      if (request.method === "POST" && match[2]) {
        const data = await reply(await readJson(request, MAX_REQUEST_BYTES, 30_000, admission.reserve));
        return await this.exclusive(`issue:${number}`, () => this.submitReply(number, data, key, owner, ip));
      }
      if (request.method === "GET" && !match[2]) {
        const includeUserReplies = url.searchParams.get("includeUserReplies") === "1";
        return await this.exclusive(`issue:${number}`, async () =>
          this.thread(number, await this.storage.get(`issue:${number}`), includeUserReplies));
      }
      throw new HttpError(404, "not_found", "Endpoint not found.");
    } catch (error) {
      if (request.body && !request.body.locked) void request.body.cancel().catch(() => {});
      return errorResponse(error);
    } finally {
      admission?.release();
    }
  }

  limits(rules) {
    return this.exclusive("rates", async () => {
      const now = this.now();
      const updates = [];
      for (const [scope, maximum, period] of rules) {
        const bucket = Math.floor(now / period);
        const key = `rate:${scope}:${bucket}`;
        const previous = await this.storage.get(key);
        const count = previous?.count ?? 0;
        if (count >= maximum) throw new HttpError(429, "rate_limited", "Too many requests. Try again later.", true,
          Math.max(1, Math.ceil(((bucket + 1) * period - now) / 1000)));
        updates.push([key, { count: count + 1, expiresAt: (bucket + 2) * period }]);
      }
      for (const [key, value] of updates) await this.storage.put(key, value);
      await this.schedule();
    });
  }

  schedule(when = this.now() + HOUR) {
    return this.exclusive("alarm-time", async () => {
      const current = await this.storage.getAlarm();
      if (current === null || current > when) await this.storage.setAlarm(when);
    });
  }

  async submit(data, ip) {
    const recordKey = `request:${data.requestId}`;
    const owner = await digestSecret(this.env.FEEDBACK_SECRET, "reply-key", data.replyKey);
    let record = await this.storage.get(recordKey);
    if (record) {
      if (!constantEqual(record.owner, owner) || record.fingerprint !== data.fingerprint) {
        throw new HttpError(409, "request_conflict", "requestId was already used with different content or credentials.");
      }
      if (record.state === "complete") return json(record.receipt);
      if (record.state === "rejected") throw new HttpError(502, "github_rejected", "GitHub rejected this submission. Contact the app maintainer.");
      if (record.state !== "uploading" && record.state !== "prepared") return this.pending(recordKey, record);
    } else {
      await this.limits([[`new:${ip}`, 3, HOUR], [`new-day:${ip}`, 8, DAY], ["new:global", 200, DAY]]);
      const marker = `<!-- r-battery-feedback:${await digestSecret(this.env.FEEDBACK_SECRET, "issue", data.requestId)} -->`;
      const attachments = data.images.map(image => ({ id: randomId(), mimeType: image.mimeType, digest: image.digest }));
      if (data.capture) attachments.push({ id: randomId(), kind: "capture", mimeType: data.capture.mimeType, digest: data.capture.digest });
      record = { kind: "issue", state: "uploading", fingerprint: data.fingerprint, owner, marker,
        attachments, createdAt: this.now(), nextCheckAt: 0, checks: 0 };
      await this.storage.put(activeKey(recordKey), { recordKey });
      await this.storage.put(recordKey, record);
    }
    if (record.state === "uploading") {
      const files = [...data.images, ...(data.capture ? [data.capture] : [])];
      for (let index = 0; index < files.length; index++) {
        const file = files[index];
        const saved = record.attachments[index];
        if (saved.uploaded) continue;
        const capture = saved.kind === "capture";
        await this.env.ATTACHMENTS.put(`attachments/${saved.id}`, file.bytes, {
          httpMetadata: { contentType: capture ? "application/octet-stream" : file.mimeType,
            ...(capture ? { contentDisposition: CAPTURE_DISPOSITION } : {}) },
          customMetadata: { createdAt: String(record.createdAt) },
        });
        saved.uploaded = true;
        await this.storage.put(recordKey, record);
      }
      const { base } = configuration(this.env);
      const safe = value => publicText(value, data.replyKey);
      const title = `[${PREFIX[data.category]}] ${publicTitle(data.device.name, data.replyKey)}`;
      const sections = [
        "通过 X-Battery 提交的用户反馈。",
        `应用版本：${safe(data.appVersion ?? "未提供")}`,
        `设备：${safe(data.device.name)}\n类型：${data.device.family}\n连接方式：${safe(data.device.connection)}`,
      ];
      if (data.device.brand) sections.push(`品牌：${safe(data.device.brand)}`);
      if (data.device.model) sections.push(`型号：${safe(data.device.model)}`);
      sections.push(`### 问题描述\n\n${safe(data.description)}`);
      if (data.diagnostics) {
        // 默认折叠冗长的诊断信息与 HID 接口清单，保持 GitHub 议题正文清爽易读。
        sections.push(
          `### 诊断信息\n\n<details>\n<summary>展开查看诊断信息</summary>\n\n${diagnosticText(data.diagnostics, data.replyKey)}\n\n</details>`
        );
      }
      const images = record.attachments.filter(attachment => attachment.kind !== "capture");
      if (images.length) sections.push("### 截图\n\n" + images.map((image, index) =>
        `![截图 ${index + 1}](${base}/attachments/${image.id})`).join("\n\n"));
      const capture = record.attachments.find(attachment => attachment.kind === "capture");
      if (capture) sections.push(`### 采集记录\n\n[下载 raw.jsonl](${base}/attachments/${capture.id})`
        + `\n\n传输记录：${data.capture.transfers}；步骤记录：${data.capture.steps}。`);
      sections.push(record.marker);
      record = { ...record, state: "prepared", title, body: sections.join("\n\n") };
      if (encoder.encode(record.body).byteLength > 60_000 || record.title.length > 250) {
        throw new HttpError(400, "rendered_too_large", "Rendered feedback is too large. Shorten the diagnostics or device name.");
      }
      await this.storage.put(recordKey, record);
    }
    return this.send(recordKey, record);
  }

  async submitReply(number, data, replyKey, owner, ip) {
    const recordKey = `reply:${number}:${data.requestId}`;
    let record = await this.storage.get(recordKey);
    if (record) {
      if (record.fingerprint !== data.fingerprint || !constantEqual(record.owner, owner)) {
        throw new HttpError(409, "request_conflict", "requestId was already used with different content.");
      }
      if (record.state === "complete") return json(record.receipt);
      if (record.state === "rejected") throw new HttpError(502, "github_rejected", "GitHub rejected this reply. Contact the app maintainer.");
      if (record.state !== "uploading" && record.state !== "prepared") return this.pending(recordKey, record);
    } else {
      await this.limits([[`reply:${number}`, 20, DAY], [`reply-ip:${ip}`, 60, DAY], ["reply:global", 1000, DAY]]);
      const marker = `<!-- r-battery-reply:${await digestSecret(this.env.FEEDBACK_SECRET, "comment", `${number}:${data.requestId}`)} -->`;
      const attachments = data.images.map(image => ({ id: randomId(), mimeType: image.mimeType, digest: image.digest }));
      if (data.capture) attachments.push({ id: randomId(), kind: "capture", mimeType: data.capture.mimeType, digest: data.capture.digest });
      record = {
        kind: "reply",
        state: "uploading",
        number,
        owner,
        fingerprint: data.fingerprint,
        marker,
        attachments,
        createdAt: this.now(),
        nextCheckAt: 0,
        checks: 0,
      };
      await this.storage.put(activeKey(recordKey), { recordKey });
      await this.storage.put(recordKey, record);
    }
    if (record.state === "uploading") {
      const files = [...data.images, ...(data.capture ? [data.capture] : [])];
      for (let index = 0; index < files.length; index++) {
        const file = files[index];
        const saved = record.attachments[index];
        if (saved.uploaded) continue;
        const capture = saved.kind === "capture";
        await this.env.ATTACHMENTS.put(`attachments/${saved.id}`, file.bytes, {
          httpMetadata: {
            contentType: capture ? "application/octet-stream" : file.mimeType,
            ...(capture ? { contentDisposition: CAPTURE_DISPOSITION } : {}),
          },
          customMetadata: { createdAt: String(record.createdAt) },
        });
        saved.uploaded = true;
        await this.storage.put(recordKey, record);
      }
      const { base } = configuration(this.env);
      const header = data.appVersion
        ? `**反馈者补充**（应用版本：${publicText(data.appVersion, replyKey)}）`
        : "**反馈者补充**";
      const sections = [header, publicText(data.body, replyKey)];
      if (data.diagnostics) {
        // 补充回复附带的匿名诊断日志同样默认折叠，保持议题讨论区清爽可读。
        sections.push(
          `### 补充诊断信息\n\n<details>\n<summary>展开查看补充诊断信息</summary>\n\n${diagnosticText(data.diagnostics, replyKey)}\n\n</details>`
        );
      }
      const images = (record.attachments ?? []).filter(attachment => attachment.kind !== "capture");
      if (images.length) {
        sections.push("### 补充截图\n\n" + images.map((image, index) =>
          `![补充截图 ${index + 1}](${base}/attachments/${image.id})`).join("\n\n"));
      }
      const capture = (record.attachments ?? []).find(attachment => attachment.kind === "capture");
      if (capture) {
        sections.push(`### 补充采集记录\n\n[下载 raw.jsonl](${base}/attachments/${capture.id})`
          + `\n\n传输记录：${data.capture.transfers}；步骤记录：${data.capture.steps}。`);
      }
      sections.push(record.marker);
      const rendered = sections.join("\n\n");
      if (encoder.encode(rendered).byteLength > 60_000) {
        throw new HttpError(400, "rendered_too_large", "Rendered reply is too large. Shorten the reply or diagnostics.");
      }
      record = { ...record, state: "prepared", body: rendered };
      await this.storage.put(recordKey, record);
    }
    return this.send(recordKey, record);
  }

  async send(recordKey, record) {
    if (record.retryAt > this.now()) throw new GithubRateLimited(Math.ceil((record.retryAt - this.now()) / 1000));
    const nextCheckAt = this.now() + 5_000;
    await this.schedule(nextCheckAt);
    const { title, body, retryAt, ...journal } = record;
    record = { ...journal, state: "sending", nextCheckAt };
    await this.storage.put(recordKey, record);
    try {
      const receipt = record.kind === "issue"
        ? await this.github.createIssue(title, body)
        : await this.github.createReply(record.number, body);
      await this.complete(recordKey, record, receipt);
      return json(receipt, 201);
    } catch (error) {
      if (error instanceof GithubRateLimited) {
        const rateLimitAttempts = (record.rateLimitAttempts ?? 0) + 1;
        const retryAfter = Math.max(error.retryAfter, Math.min(3600, 60 * 2 ** Math.min(rateLimitAttempts - 1, 6)));
        const retryAt = this.now() + retryAfter * 1000;
        await this.storage.put(recordKey, { ...record, state: "prepared", title, body, retryAt, rateLimitAttempts });
        await this.schedule(retryAt);
        throw new GithubRateLimited(retryAfter);
      }
      if (error instanceof GithubRejected) {
        await this.storage.put(recordKey, { ...record, state: "rejected", rejectedAt: this.now() });
        throw new HttpError(502, "github_rejected", "GitHub rejected this submission. Contact the app maintainer.");
      }
      // A transport failure can occur after GitHub accepted the write.
      await this.storage.put(recordKey, { ...record, state: "pending" });
      return json(PENDING, 202, { "Retry-After": "5" });
    }
  }

  async complete(recordKey, record, receipt) {
    if (record.kind === "issue") {
      await this.exclusive(`issue:${receipt.number}`, async () => {
        const existing = await this.storage.get(`issue:${receipt.number}`);
        if (existing && !constantEqual(existing.owner, record.owner)) throw new Error("Issue ownership conflict.");
        await this.storage.put(`issue:${receipt.number}`, { owner: record.owner, createdAt: record.createdAt });
      });
    } else {
      const issue = await this.storage.get(`issue:${record.number}`);
      if (issue) await this.storage.put(`issue:${record.number}`, { owner: issue.owner, createdAt: issue.createdAt });
    }
    const { title, body, recoveryPage, ...minimal } = record;
    await this.storage.put(recordKey, { ...minimal, state: "complete", receipt, completedAt: this.now() });
    await this.forgetActive(recordKey);
  }

  async forgetActive(recordKey) {
    // The terminal record is already durable. A failed marker deletion is
    // harmless: the next alarm sees the terminal record and removes it.
    try { await this.storage.delete(activeKey(recordKey)); } catch { /* alarm retries cleanup */ }
  }

  async pending(recordKey, record) {
    if (this.now() >= record.nextCheckAt) {
      const recovered = await this.reconcile(recordKey, record);
      if (recovered) return json(recovered);
      record = await this.storage.get(recordKey);
    }
    const retryAfter = Math.max(5, Math.ceil((record.nextCheckAt - this.now()) / 1000));
    return json({ status: "pending", retryAfter }, 202, { "Retry-After": String(retryAfter) });
  }

  async reconcile(recordKey, record) {
    let continuing = false;
    try {
      const checkpoint = async recoveryPage => {
        const updated = { ...record, recoveryPage };
        await this.storage.put(recordKey, updated);
        record = updated;
      };
      const receipt = record.kind === "issue"
        ? await this.github.findIssue(record.marker, record.createdAt, record.recoveryPage, checkpoint)
        : await this.github.findReply(record.number, record.marker, record.recoveryPage, checkpoint);
      if (receipt) { await this.complete(recordKey, record, receipt); return receipt; }
      continuing = record.recoveryPage !== null;
    } catch { /* Keep the journal; no blind retry after an uncertain write. */ }
    const checks = continuing ? record.checks : record.checks + 1;
    const nextCheckAt = this.now() + (continuing ? 5_000 : Math.min(HOUR, 5_000 * 2 ** Math.min(checks, 10)));
    await this.storage.put(recordKey, { ...record, state: "pending", checks, nextCheckAt });
    await this.schedule(nextCheckAt);
    return null;
  }

  async thread(number, stored, includeUserReplies = false) {
    // 兼容旧版客户端（<= 1.5.27）：未携带 includeUserReplies=1 时仍仅返回维护者回复。
    const project = result => includeUserReplies
      ? result
      : { ...result, comments: result.comments.filter(comment => comment.isMaintainer) };
    if (stored.cache && stored.cacheSchema === 2 && stored.cacheUntil > this.now()) {
      return json(project(stored.cache));
    }
    let result;
    try { result = await this.github.thread(number); }
    catch (error) {
      if (error instanceof GithubRejected && [404, 410].includes(error.status)) {
        throw new HttpError(404, "not_found", "The GitHub issue is no longer available.");
      }
      throw new HttpError(503, "github_unavailable", "Could not load feedback updates. Try again later.", true);
    }
    if (encoder.encode(JSON.stringify(result)).byteLength < 96 * 1024) {
      await this.storage.put(`issue:${number}`, {
        ...stored,
        cache: result,
        cacheSchema: 2,
        cacheUntil: this.now() + 30_000,
      });
    }
    return json(project(result));
  }

  async migrateActiveRecords(more) {
    // Rebuild once even on v1 stores: v1 could checkpoint a partially written page.
    if (await this.storage.get("maintenance:active-v2")) return;
    let complete = true;
    for (const prefix of ["request:", "reply:"]) {
      const cursorKey = `scan:legacy-v2:${prefix}`;
      const cursor = await this.storage.get(cursorKey);
      if (cursor === true) continue;
      const rows = await this.storage.list({ prefix, limit: LEGACY_SCAN_LIMIT,
        ...(cursor ? { startAfter: cursor } : {}) });
      // Marker writes are idempotent. A failure must replay this same page.
      for (const [key, record] of rows) {
        if (needsMaintenance(record)) await this.storage.put(activeKey(key), { recordKey: key });
      }
      if (rows.size === LEGACY_SCAN_LIMIT) {
        await this.storage.put(cursorKey, [...rows.keys()].at(-1));
        more();
        complete = false;
      } else {
        await this.storage.put(cursorKey, true);
      }
    }
    if (complete) {
      await this.storage.delete("scan:request");
      await this.storage.delete("scan:reply");
      await this.storage.put("maintenance:active-v2", true);
    }
  }

  async cleanRates(now) {
    // Other alarms (e.g. retrying a reply in five seconds) share the same timer.
    const due = await this.storage.get("maintenance:rates-after");
    const cursor = await this.storage.get("scan:rate");
    if (due > now) return cursor ? due : now + HOUR;
    const rows = await this.storage.list({ prefix: "rate:", limit: RATE_SCAN_LIMIT,
      ...(cursor ? { startAfter: cursor } : {}) });
    for (const [key, value] of rows) {
      if (value.expiresAt < now) await this.storage.delete(key);
    }
    await this.storage.put("maintenance:rates-after", now + RATE_SCAN_INTERVAL);
    if (rows.size === RATE_SCAN_LIMIT) {
      await this.storage.put("scan:rate", [...rows.keys()].at(-1));
      return now + RATE_SCAN_INTERVAL;
    }
    if (cursor) await this.storage.delete("scan:rate");
    return now + HOUR;
  }

  alarm() {
    return this.exclusive("maintenance", async () => {
      const now = this.now();
      let next = now + HOUR;
      try {
        try {
          await this.migrateActiveRecords(() => { next = Math.min(next, now + 60_000); });
        } catch {
          next = Math.min(next, now + 60_000);
        }
        try {
          next = Math.min(next, await this.cleanRates(now));
        } catch {
          next = Math.min(next, now + 60_000);
        }

        let checked = 0;
        let cleaned = 0;
        const cursor = await this.storage.get("scan:active");
        const rows = await this.storage.list({ prefix: ACTIVE_PREFIX, limit: ACTIVE_SCAN_LIMIT,
          ...(cursor ? { startAfter: cursor } : {}) });
        let last;
        let resumeAfter;
        for (const [markerKey, marker] of rows) {
          const before = last;
          last = markerKey;
          const key = marker.recordKey;
          if (typeof key !== "string" || (!key.startsWith("request:") && !key.startsWith("reply:"))) {
            await this.storage.delete(markerKey);
            continue;
          }
          const scope = key.startsWith("reply:") ? `issue:${key.split(":")[1]}` : key;
          if (this.queues.has(scope)) {
            next = Math.min(next, now + 5_000);
            continue;
          }
          try {
            await this.exclusive(scope, async () => {
              let record = await this.storage.get(key);
              if (!record || !needsMaintenance(record)) {
                await this.storage.delete(activeKey(key));
                return;
              }
              const retrying = record.state === "prepared" && record.retryAt !== undefined;
              if (retrying || ["sending", "pending"].includes(record.state)) {
                const due = retrying ? record.retryAt : record.nextCheckAt;
                if (due <= now && checked < 3) {
                  checked++;
                  if (retrying) await this.send(key, record);
                  else await this.reconcile(key, record);
                } else {
                  if (due <= now) resumeAfter ??= before;
                  next = Math.min(next, Math.max(now + 5_000, due));
                }
              }
              if (!retrying && ["uploading", "prepared", "rejected"].includes(record.state)) {
                const cleanupAt = record.createdAt + DAY;
                if (cleanupAt < now && cleaned < 3) {
                  cleaned++;
                  const { title, body, ...minimal } = record;
                  record = { ...minimal, state: "rejected" };
                  await this.storage.put(key, record);
                  for (const attachment of record.attachments ?? []) await this.env.ATTACHMENTS.delete(`attachments/${attachment.id}`);
                  await this.storage.put(key, { ...record, attachments: [] });
                  await this.storage.delete(activeKey(key));
                } else {
                  if (cleanupAt < now) resumeAfter ??= before;
                  next = Math.min(next, Math.max(now + 5_000, cleanupAt));
                }
              }
            });
          } catch (error) {
            next = Math.min(next, now + (error instanceof GithubRateLimited ? error.retryAfter * 1000 : 60_000));
          }
        }
        // Continue at the first due item we could not service. Otherwise three
        // repeatedly failing attachments can monopolize every cleanup pass.
        if (resumeAfter || rows.size === ACTIVE_SCAN_LIMIT) {
          await this.storage.put("scan:active", resumeAfter ?? last);
          next = Math.min(next, now + 5 * 60_000);
        } else if (cursor) {
          await this.storage.delete("scan:active");
          next = Math.min(next, now + 60_000);
        }
      } catch {
        next = Math.min(next, now + 60_000);
      } finally {
        await this.exclusive("alarm-time", async () => {
          const scheduled = await this.storage.getAlarm();
          await this.storage.setAlarm(scheduled > now ? Math.min(scheduled, next) : next);
        });
      }
    });
  }
}
