{
  lib,
  rustPlatform,
  pkg-config,
  makeWrapper,
  kdePackages,
  qt6,
  wayland,
  libxkbcommon,
  libGL,
  libX11,
  libXcursor,
  libXext,
  libXfixes,
  libXi,
  libXinerama,
  libXrandr,
  curl,
  xdg-utils,
}:
let
  inherit (kdePackages) kwin kconfig kcoreaddons kwindowsystem kstatusnotifieritem;
  runtimeLibs = [
    wayland libxkbcommon libGL libX11 libXcursor libXext libXfixes libXi libXinerama libXrandr
  ];
  targets = [ "-p" "filide-fluctus-cursor" "-p" "cursor-kwin-engine" ];
in
rustPlatform.buildRustPackage {
  pname = "filide-fluctus-cursor";
  version = (lib.importTOML ../../Cargo.toml).workspace.package.version;
  src = lib.cleanSource ../..;
  cargoLock.lockFile = ../../Cargo.lock;
  cargoBuildFlags = targets;
  cargoTestFlags = targets;

  nativeBuildInputs = [ pkg-config makeWrapper qt6.wrapQtAppsHook ];
  buildInputs = [
    qt6.qtbase qt6.qtdeclarative kwin kconfig kcoreaddons kwindowsystem kstatusnotifieritem
    wayland libxkbcommon libGL
  ];

  # Only the tray is a Qt application; the engine is launched directly by KWin.
  dontWrapQtApps = true;
  postPatch = ''
    substituteInPlace poc/kwin-effect/fluctus_cursor_effect.cpp \
      --replace-fail 'QStandardPaths::findExecutable(QStringLiteral("fluctuscursor-kwin-engine"))' \
        "QStringLiteral(\"$out/bin/fluctuscursor-kwin-engine\")"
  '';

  postBuild = ''
    export MOC=${qt6.qtbase}/libexec/moc
    export KWIN_INC=${kwin.dev}/include/kwin
    export KF6_INC="-I${kcoreaddons.dev}/include/KF6/KCoreAddons \
      -I${kconfig.dev}/include/KF6/KConfigCore -I${kconfig.dev}/include/KF6/KConfig \
      -I${kwindowsystem.dev}/include/KF6/KWindowSystem \
      -I${kstatusnotifieritem.dev}/include/KF6/KStatusNotifierItem"
    bash poc/kwin-effect/build.sh
    bash poc/linux-tray/build.sh
  '';

  postInstall = ''
    install -Dm755 poc/linux-tray/build/fluctus-cursor-tray -t $out/bin
    install -Dm755 poc/kwin-effect/build/fluctuscursor.so \
      -t $out/${qt6.qtbase.qtPluginPrefix}/kwin/effects/plugins
    install -Dm644 assets/app-icon.png $out/share/icons/hicolor/256x256/apps/filide-fluctus-cursor.png
    install -Dm644 packaging/linux/filide-fluctus-cursor.desktop -t $out/share/applications
    install -Dm644 packaging/linux/filide-fluctus-cursor-tray.desktop -t $out/etc/xdg/autostart

    # The Hyprland backend loads libwayland-client.so.0 at runtime via dlopen.
    wrapProgram $out/bin/fluctuscursor-kwin-engine \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath [ wayland ]}
    wrapProgram $out/bin/Filide-Fluctus-Cursor \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibs} \
      --suffix PATH : ${lib.makeBinPath [ curl kdePackages.kdialog xdg-utils ]}
    ln -s Filide-Fluctus-Cursor $out/bin/filide-fluctus-cursor
    wrapQtApp $out/bin/fluctus-cursor-tray \
      --set-default FLUCTUS_CURSOR_APP $out/bin/Filide-Fluctus-Cursor \
      --set-default FLUCTUS_TRAY_ICON $out/share/icons/hicolor/256x256/apps/filide-fluctus-cursor.png
  '';

  meta = {
    description = "Dynamic vector cursor engine with a KDE Plasma 6 Wayland KWin effect";
    homepage = "https://github.com/FloranceYeh/Filide-Fluctus-Cursor";
    license = lib.licenses.gpl3Only;
    mainProgram = "filide-fluctus-cursor";
    platforms = [ "x86_64-linux" ];
  };
}
