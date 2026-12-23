// Soxta Telegram: har so'rovning nomini yozadi, yuklangan rasmni qaytarib beradi. Ishga tushirish: node telegram.mjs [port]
import { createServer } from "node:http";
let n = 0, hook = "";
const photos = new Map();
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
  console.log(method);
  res.setHeader("content-type", "application/json");
  res.end(JSON.stringify({ ok: true, result: answers[method]?.(body) ?? {} }));
}).listen(Number(process.argv[2] ?? 8099));
