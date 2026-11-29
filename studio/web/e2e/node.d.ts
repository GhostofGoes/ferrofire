// Just the one Node call the Hardware mode spec makes (docker exec into the studio's container); no @types/node.
declare module "node:child_process" {
  export function execFileSync(file: string, args: string[], options: { encoding: "utf8" }): string;
}
