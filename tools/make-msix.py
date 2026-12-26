#!/usr/bin/env python3
"""Packs a built Vedora for Windows as an MSIX.

    python3 tools/make-msix.py target/x86_64-pc-windows-gnu/release --out Vedora.msix

Needs Pillow, and `makeappx` from the Windows SDK or `makemsix` from
https://github.com/microsoft/msix-packaging, on the path or given with --packer.

The Microsoft Store refuses a package whose --name and --publisher are not the ones it gave the app:
Partner Center shows both under Product management, Product identity. The Store signs what it takes,
so that one needs no signature. A package handed out any other way does, by a certificate whose
subject is --publisher: --pfx signs it, with `osslsigncode` and the password in MSIX_PASSWORD.
"""

import argparse
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path
from xml.sax.saxutils import quoteattr

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
LOGOS = {"StoreLogo": (50, 50), "Square44x44Logo": (44, 44), "Square150x150Logo": (150, 150), "Wide310x150Logo": (310, 150)}

MANIFEST = """<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  IgnorableNamespaces="uap rescap">
  <Identity Name={name} Publisher={publisher} Version={version} ProcessorArchitecture="x64" />
  <Properties>
    <DisplayName>Vedora</DisplayName>
    <PublisherDisplayName>{maker}</PublisherDisplayName>
    <Description>{about}</Description>
    <Logo>Assets\\StoreLogo.png</Logo>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.17763.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>
  <Resources>
    <Resource Language="en-us" />
  </Resources>
  <Applications>
    <Application Id="Vedora" Executable="vedora.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="Vedora" Description={about_attr} BackgroundColor="transparent"
        Square150x150Logo="Assets\\Square150x150Logo.png" Square44x44Logo="Assets\\Square44x44Logo.png">
        <uap:DefaultTile Wide310x150Logo="Assets\\Wide310x150Logo.png" />
      </uap:VisualElements>
      <Extensions>
        <uap:Extension Category="windows.fileTypeAssociation">
          <uap:FileTypeAssociation Name="document">
            <uap:DisplayName>Document</uap:DisplayName>
            <uap:SupportedFileTypes>
{types}
            </uap:SupportedFileTypes>
          </uap:FileTypeAssociation>
        </uap:Extension>
      </Extensions>
    </Application>
  </Applications>
  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
  </Capabilities>
</Package>
"""


def logo(icon, size, to):
    picture = Image.new("RGBA", size)
    side = min(size)
    small = icon.resize((side, side), Image.LANCZOS)
    picture.paste(small, ((size[0] - side) // 2, (size[1] - side) // 2))
    picture.save(to)


def main():
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("built", type=Path, help="the folder with vedora.exe in it")
    ask.add_argument("--out", type=Path, required=True)
    ask.add_argument("--name", default="Yova.Vedora", help="Package/Identity/Name in Partner Center")
    ask.add_argument("--publisher", default="CN=Yova", help="Package/Identity/Publisher in Partner Center")
    ask.add_argument("--maker", default="Yova", help="Package/Properties/PublisherDisplayName in Partner Center")
    ask.add_argument("--packer", default=shutil.which("makeappx") or shutil.which("makemsix"))
    ask.add_argument("--pfx", type=Path)
    given = ask.parse_args()
    if not given.packer:
        ask.error("neither makeappx nor makemsix was found")

    config = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text(encoding="utf-8"))
    bundle = config["bundle"]
    kinds = [e for f in bundle["fileAssociations"] for e in f["ext"]]
    with tempfile.TemporaryDirectory() as folder:
        stage = Path(folder) / "package"
        (stage / "Assets").mkdir(parents=True)
        shutil.copy(given.built / "vedora.exe", stage)
        # Beside the program only where it was built with MinGW
        if (given.built / "WebView2Loader.dll").exists():
            shutil.copy(given.built / "WebView2Loader.dll", stage)
        shutil.copy(ROOT / "LICENSE", stage / "LICENSE.txt")
        icon = Image.open(ROOT / "src-tauri/icons/icon.png").convert("RGBA")
        for name, size in LOGOS.items():
            logo(icon, size, stage / "Assets" / f"{name}.png")
        (stage / "AppxManifest.xml").write_text(MANIFEST.format(
            name=quoteattr(given.name), publisher=quoteattr(given.publisher), maker=given.maker,
            # The Store keeps the fourth number for itself
            version=quoteattr(config["version"] + ".0"),
            about=bundle["shortDescription"], about_attr=quoteattr(bundle["shortDescription"]),
            types="\n".join(f"              <uap:FileType>.{e}</uap:FileType>" for e in kinds),
        ), encoding="utf-8")

        plain = Path(folder) / "plain.msix"
        slash = "/" if "makeappx" in Path(given.packer).name.lower() else "-"
        subprocess.run([given.packer, "pack", f"{slash}d", stage, f"{slash}p", plain], check=True)
        given.out.unlink(missing_ok=True)
        if given.pfx:
            subprocess.run(["osslsigncode", "sign", "-pkcs12", given.pfx, "-readpass", "/dev/stdin", "-h", "sha256",
                            "-n", "Vedora", "-in", plain, "-out", given.out],
                           input=os.environ["MSIX_PASSWORD"].encode(), check=True)
        else:
            shutil.copy(plain, given.out)
    print(given.out)


if __name__ == "__main__":
    main()
