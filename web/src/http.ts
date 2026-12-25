/** Server xatosi: matni odamga ko'rsatishga tayyor keladi. */
export class HttpError extends Error {
  constructor(public status: number, message: string) {
    super(message);
  }
}

export async function http<T>(url: string, init?: RequestInit): Promise<T> {
  const res = await fetch(url, init).catch(() => {
    throw new HttpError(0, "Internet yo'q yoki server javob bermadi");
  });
  const body = await res.json().catch(() => undefined);
  if (!res.ok) throw new HttpError(res.status, body?.message ?? (res.status === 429 ? "Juda ko'p so'rov ketdi. Bir daqiqadan keyin qayta urinib ko'ring" : 'Serverda xato, birozdan keyin urinib ko\'ring'));
  return body as T;
}
/** Orval hamma so'rov xatosini shu tur deb biladi. */
export type ErrorType<_> = HttpError;
