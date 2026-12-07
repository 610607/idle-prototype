/** 把几段类名拼成一个 className：假值跳过。部件只拼 style.css 里已有的类，外观全在那里。 */
export function cx(...parts: (string | false | null | undefined)[]): string {
  return parts.filter(Boolean).join(' ');
}
