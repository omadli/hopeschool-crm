// Soxta Telegram: har so'rovning nomini yozadi, yuklangan rasmni qaytarib beradi. Ishga tushirish: node telegram.mjs [port]
import { createServer } from "node:http";
import { deflateSync } from "node:zlib";
let n = 0, hook = "";
const photos = new Map(), widgets = [];
const answers = {
  getMe: () => ({ id: 1, is_bot: true, username: "sinov_bot" }),
  getUpdates: () => [{ update_id: 1, message: { chat: { id: -1001234567890, title: "Hope School hodisalar", type: "supergroup" } } }],
  getWebhookInfo: () => ({ url: hook }),
  setWebhook: (body) => { hook = /https?:[^\r]*/.exec(body.toString())[0]; return true; },
  getChat: () => ({ is_forum: true }),
  getChatMember: () => ({ status: "administrator", can_manage_topics: true }),
  createForumTopic: () => ({ message_thread_id: ++n }),
  sendPhoto: (body) => {
    const id = `rasm-${++n}`;
    // JPEG boshidan oxirigacha
    photos.set(id, body.subarray(body.indexOf("ffd8ff", 0, "hex"), body.lastIndexOf("ffd9", undefined, "hex") + 2));
    return { photo: [{ file_id: id }] };
  },
  sendVideo: (body) => {
    const text = body.toString("latin1");
    // Qayta yuborilganda faylning o'zi emas, file_id keladi.
    if (!text.includes('name="video"; filename')) return {};
    const id = `rasm-${++n}`; const cover = body.lastIndexOf("muqova.jpg");
    if (cover < 0) return { video: { file_id: `video-${n}` } };
    photos.set(id, body.subarray(body.indexOf("ffd8ff", cover, "hex"), body.lastIndexOf("ffd9", undefined, "hex") + 2));
    return { video: { file_id: `video-${n}`, thumbnail: { file_id: id } } };
  },
  // Telegram'dagi chegara: zlib bilan siqilganda 4096 bayt. Oxirgisini brauzerda ko'rish: /widget/1, /widget/2 ...
  sendWidget: (body) => {
    const widget = /name="html"[^]*?\r\n\r\n([^]*?)\r\n--/.exec(body.toString())[1];
    widgets.push(widget);
    if (deflateSync(widget, { level: 9 }).length > 4096) throw new Error("widget juda katta");
    return {};
  },
  getFile: (body) => ({ file_path: /rasm-\d+/.exec(body.toString())?.[0] }),
};
createServer(async (req, res) => {
  const body = Buffer.concat(await req.toArray());
  const method = req.url.split("?")[0].split("/").pop();
  if (req.method === "GET" && req.url.startsWith("/file/")) {
    const photo = photos.get(method);
    res.writeHead(photo ? 200 : 404).end(photo);
    return;
  }
  if (req.url.startsWith("/widget/")) {
    res.setHeader("content-type", "text/html; charset=utf-8");
    res.end(widgets.at(-Number(method)));
    return;
  }
  const reply = /"message_id":(\d+)/.exec(body.toString("latin1"))?.[1];
  const album = method === "sendMediaGroup" ? ` ${body.toString().match(/"type":"(photo|video)"/g)?.length} ta` : "";
  console.log(method + album + (reply ? ` javob ${reply}` : ""));
  res.setHeader("content-type", "application/json");
  res.end(JSON.stringify({ ok: true, result: answers[method]?.(body) ?? {} }));
}).listen(Number(process.argv[2] ?? 8099));
