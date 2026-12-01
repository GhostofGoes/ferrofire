# Pull-bridge

Where multicast is not available, or you do not want every RTU to receive every tag, a field device can pull its tags instead of having all of them pushed.

## Why pull

The provider pushes every tag to every subscriber. Without multicast, N RTUs would cost N copies of the whole tag list. `ferrofire pull-bridge` runs next to one field device, asks the provider for just that device's tags once per tick, and republishes the reply on a local endpoint. A stock (push-subscribing) bennu field device needs no change.

## Run it

```
ferrofire pull-bridge --server tcp://provider:5555 --rate 100 \
    --tags-from /etc/sceptre/config.xml --publish udp://127.0.0.1:40000
```

| Option | Meaning |
|---|---|
| `--server` | The provider's request endpoint. Default `tcp://127.0.0.1:5555`. |
| `--tags-from` | A field device `config.xml`: the names of the `<analog>` and `<binary>` points in its `<input>`. |
| `--tags a,b,c` | The tags to poll, instead of `--tags-from`. One of the two is required. |
| `--rate` | Poll period in milliseconds. Default 100. |
| `--publish` | Where to publish. Required. Use the same string as the field device's `<input><endpoint>`, and point the device at that loopback endpoint. A stock bennu field device accepts a plain unicast `udp://127.0.0.1:40000`. |

A `READ` may name several tags, `READ=a,b,c`. The reply is one `ACK=a:1,b:2,c:3,` in the update format and request order. An unknown tag fails the whole request with `ERR=Tag 'x' not found`. `READ=tag` with one tag is unchanged.

The request has no trailing comma. The stock `bennu-simulink-provider` takes everything after `READ=` as one tag name, so it answers a single tag with a bare `ACK=value` and never a batch. For that reason `probe read`, `probe diff` and `pull-bridge` read the bare reply and, when a batch gets an `ERR`, ask tag by tag.

## Behaviour on failure

- At startup the bridge asks the provider for its tag list (`QUERY`) and exits 1, naming any tag the provider does not have. An unknown tag would otherwise fail every batch and nothing would ever be published.
- A request that times out is retried once. If that fails too, or the provider answers `ERR`, nothing is published. The field device keeps its last values, as when a push provider goes quiet. The failure is logged with the provider's text and repeated every 10 s while it lasts.
- Ticks missed while a slow request was pending are skipped, not replayed back to back.

## Limits

- Tags repeated in the list or the config are asked for once. More than 200 tags are split over several `READ`s and published together as one update.
- Writes are untouched: the field device still sends `WRITE` to the provider.

Numbers: [transport comparison](bench/transport-comparison.md).
