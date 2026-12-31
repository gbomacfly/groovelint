# App for TrueNAS

`groovelint` is the folder `ix-dev/community/groovelint` for a pull request at [truenas/apps](https://github.com/truenas/apps).
They want an issue first, and the icon and two pictures from `docs/images` attached, which they put on their own server.

To test it, copy the folder into a fork of theirs and run:

```sh
.github/scripts/ci.py --app groovelint --train community --test-file basic-values.yaml
```

Once it is in the catalogue, they update the version by themselves, and this folder can go.

---

`groovelint` ist der Ordner `ix-dev/community/groovelint` für einen Pull Request bei [truenas/apps](https://github.com/truenas/apps).
Sie möchten vorher ein Issue, und im Pull Request das Icon und zwei Bilder aus `docs/images`, die sie auf ihren eigenen Server legen.

Zum Testen den Ordner in einen Fork davon kopieren und den Befehl oben ausführen. Ist die App im Katalog, aktualisieren sie
die Version selbst, und dieser Ordner kann weg.
