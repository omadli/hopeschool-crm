// Soxta Telegram: har so'rovning nomini yozadi. Ishga tushirish: node telegram.mjs [port]
import { createServer } from "node:http";
let n = 0;
const answers = {
  getMe: () => ({ id: 1, is_bot: true, username: "sinov_bot" }),
  getUpdates: () => [{ update_id: 1, message: { chat: { id: -1001234567890, title: "Hope School hodisalar", type: "supergroup" } } }],
  createForumTopic: () => ({ message_thread_id: ++n }),
  sendPhoto: () => ({ photo: [{ file_id: `rasm-${++n}` }] }),
};
createServer((req, res) => {
  const method = req.url.split("/").pop();
  req.resume().on("end", () => {
    console.log(method);
    res.setHeader("content-type", "application/json");
    res.end(JSON.stringify({ ok: true, result: answers[method]?.() ?? {} }));
  });
}).listen(Number(process.argv[2] ?? 8099));
