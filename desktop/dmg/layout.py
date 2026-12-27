"""Regenerate FinderLayout after changing the installer geometry.

Only this design step needs ds-store==1.3.1 and mac-alias==2.2.2.
Release builds copy the result so they need neither Finder nor its permissions.
"""
from datetime import datetime, timezone
from pathlib import Path

from ds_store import DSStore
from mac_alias import Alias, TargetInfo, VolumeInfo, ALIAS_NO_CNID


# Resolve by path on the mounted volume, without build-machine file IDs.
epoch = datetime(1904, 1, 1, tzinfo=timezone.utc)
background = Alias(
    volume=VolumeInfo("RiffLumen", epoch, b"H+", 0, 0, b"\0\0"),
    target=TargetInfo(0, ".background.tiff", 2, ALIAS_NO_CNID, epoch, b"\0" * 4, b"\0" * 4,
                      folder_name="RiffLumen", carbon_path=b"RiffLumen:.background.tiff",
                      posix_path="/.background.tiff"),
)

with DSStore.open(str(Path(__file__).with_name("FinderLayout")), "w+") as store:
    store["."]["vSrn"] = ("long", 1)
    store["."]["icvl"] = ("type", b"icnv")
    store["."]["bwsp"] = dict(
        WindowBounds="{{180, 140}, {660, 422}}",
        ShowToolbar=False, ShowSidebar=False, ShowStatusBar=False,
        ShowTabView=False, ShowPathbar=False, ContainerShowSidebar=False,
    )
    store["."]["icvp"] = dict(
        viewOptionsVersion=1, backgroundType=2, backgroundImageAlias=background.to_bytes(),
        backgroundColorRed=0.08, backgroundColorGreen=0.09, backgroundColorBlue=0.11,
        arrangeBy="none", iconSize=112.0, textSize=13.0, labelOnBottom=True,
        showItemInfo=False, showIconPreview=True, scrollPositionX=0.0, scrollPositionY=0.0,
        gridSpacing=100.0, gridOffsetX=0.0, gridOffsetY=0.0,
    )
    store["RiffLumen.app"]["Iloc"] = (165, 170)
    store["Applications"]["Iloc"] = (495, 170)
