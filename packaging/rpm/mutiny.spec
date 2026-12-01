%global debug_package %{nil}

Name:           mutiny
Version:        %{_mutiny_version}
Release:        1%{?dist}
Summary:        Pure Rust and GTK4 desktop terminal with pane mobility and MCP
License:        AGPL-3.0-or-later
URL:            https://github.com/GlassHaven/Mutiny
Requires:       gtk4 >= 4.22
Recommends:     tmux
Recommends:     openssh-clients

%description
Mutiny is a Wayland and X11 desktop terminal built in pure Rust and gtk4-rs.
Panes move across splits, tabs, and windows without restarting shells, and
humans and agents share one consent-gated verb surface locally or paired with
Haven over encrypted tunnels.

%install
mkdir -p %{buildroot}%{_bindir} %{buildroot}%{_datadir}
install -m 0755 %{_mutiny_bin} %{buildroot}%{_bindir}/mutiny
%{buildroot}%{_bindir}/mutiny install-desktop \
  --data-dir %{buildroot}%{_datadir} \
  --exec %{_bindir}/mutiny >/dev/null
mkdir -p %{buildroot}%{_licensedir}/%{name}
install -m 0644 %{_mutiny_root}/LICENSE %{buildroot}%{_licensedir}/%{name}/LICENSE
install -m 0644 %{_mutiny_root}/NOTICE %{buildroot}%{_licensedir}/%{name}/NOTICE

%files
%license LICENSE NOTICE
%{_bindir}/mutiny
%{_datadir}/applications/dev.mutiny.Terminal.desktop
%{_datadir}/icons/hicolor/*/apps/dev.mutiny.Terminal*.png
%{_datadir}/icons/hicolor/scalable/apps/dev.mutiny.Terminal*.svg
