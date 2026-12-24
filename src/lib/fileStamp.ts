/** Local date and time, safe to use in a file name. */
export function fileStamp(now: Date): [string, string] {
  const two = (value: number) => String(value).padStart(2, "0");
  return [
    `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`,
    `${two(now.getHours())}-${two(now.getMinutes())}-${two(now.getSeconds())}`
  ];
}
