/**
 * What lies between one guest and the host. It passes everything on, as a router does, until a test cuts it or lets
 * it fall silent. Only the address in the headers is changed, since the host answers to no other than its own.
 */
import { createServer, request, type IncomingHttpHeaders, type Server } from 'node:http';
import { connect, type AddressInfo, type Socket } from 'node:net';
import { networkInterfaces } from 'node:os';

/** An address that other computers in the house would use, so the page is as insecure as that of "Same Wi-Fi". */
export const homeAddress = (): string | undefined =>
  Object.values(networkInterfaces()).flat().find((one) => one?.family === 'IPv4' && !one.internal)?.address;

export class Wire {
  #server: Server;
  #host: string;
  #address: string;
  /** Both ends of every conversation that is on. */
  #ends = new Set<Socket>();
  #isSilent = false;

  private constructor(link: string, address: string) {
    this.#host = new URL(link).host;
    this.#address = address;
    this.#server = createServer((asked, answer) => {
      const onward = request({ ...this.#place(), method: asked.method, path: asked.url, headers: this.#toHost(asked.headers) }, (said) => {
        const policy = said.headers['content-security-policy'];
        const headers = { ...said.headers };
        if (typeof policy === 'string') headers['content-security-policy'] = policy.replaceAll(this.#host, this.#here);
        answer.writeHead(said.statusCode!, headers);
        said.pipe(answer);
      });
      onward.on('error', () => answer.destroy());
      asked.pipe(onward);
    });
    this.#server.on('upgrade', (asked, guest: Socket, first: Buffer) => {
      guest.on('error', () => {});
      if (this.#isSilent) return void guest.destroy();
      const { hostname, port } = this.#place();
      const host = connect(port, hostname, () => {
        const headers = Object.entries(this.#toHost(asked.headers)).map(([name, value]) => `${name}: ${String(value)}`);
        host.write([`GET ${asked.url} HTTP/1.1`, ...headers, '', ''].join('\r\n'));
        host.write(first);
        host.pipe(guest);
        guest.pipe(host);
      });
      for (const [end, other] of [[host, guest], [guest, host]] as const) {
        end.setNoDelay(true);
        end.on('error', () => {});
        end.on('close', () => {
          this.#ends.delete(end);
          other.destroy();
        });
        this.#ends.add(end);
      }
    });
  }

  static async to(link: string, address = '127.0.0.1'): Promise<Wire> {
    const wire = new Wire(link, address);
    await new Promise<void>((resolve) => wire.#server.listen(0, address, resolve));
    return wire;
  }

  get #here(): string {
    return `${this.#address}:${(this.#server.address() as AddressInfo).port}`;
  }
  #place(): { hostname: string; port: number } {
    const [hostname, port] = this.#host.split(':');
    return { hostname: hostname!, port: Number(port) };
  }
  #toHost(headers: IncomingHttpHeaders): IncomingHttpHeaders {
    const changed = { ...headers, host: this.#host };
    if (headers.origin) changed.origin = headers.origin.replace(this.#here, this.#host);
    return changed;
  }

  /** The same link by way of this wire. */
  link(link: string): string {
    return link.replace(this.#host, this.#here);
  }

  /** Both sides notice at once. */
  cut(): void {
    for (const end of this.#ends) end.destroy();
  }
  /** Like a phone that leaves the house: nothing arrives any more, and nobody is told. */
  fallSilent(): void {
    this.#isSilent = true;
    for (const end of this.#ends) {
      end.unpipe();
      end.pause();
    }
  }
  /** Back in the house. The old conversation is lost, a new one can begin. */
  carryOn(): void {
    this.#isSilent = false;
    this.cut();
  }

  async close(): Promise<void> {
    this.cut();
    this.#server.closeAllConnections();
    await new Promise((resolve) => this.#server.close(resolve));
  }
}
