# Faster local release calls (#91)

Decision: [agent](../../adr/measure-calls-once.md). Make the Linux two-person checks reproducible without the
private scripts. Preserve the eight direct/relay combinations, two 190 kbit/s trials, the 220 kbit/s trial and
both page cases. Run the two 190 kbit/s trials only on request. Report the three historically omitted cases
as skipped, never passed. Keep failures visible,
including #87 and the original page traffic result. No product, queue, CI or release automation changes.

## Acceptance

- Explain each old check and its replacement. Check speech, movement, settings, transitions, compatibility,
  actual encoding and graceful exits. Preserve real timing windows and exercise negative cases.
- Separate queue, preparation, measured wall time and scenario/phase timers. Aim for under five minutes prepared.
  Compare on the same machine, identify changed inputs and report any remaining costs or missing evidence.
- Use only private synthetic devices, loopback and local inputs. No binaries, codecs or run output in Git.
  Follow [the test rules](../../TESTS.md) and exclude quick builds during measurement.
