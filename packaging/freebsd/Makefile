PORTNAME=	mutiny
DISTVERSIONPREFIX=	v
DISTVERSION=	1.1.0
CATEGORIES=	x11

MAINTAINER=	ports@FreeBSD.org
COMMENT=	Pure Rust and GTK4 desktop terminal with pane mobility and MCP
WWW=		https://github.com/GlassHaven/Mutiny

LICENSE=	AGPLv3+
LICENSE_FILE=	${WRKSRC}/LICENSE

USES=		cargo gnome pkgconfig
USE_GITHUB=	yes
GH_ACCOUNT=	GlassHaven
GH_PROJECT=	Mutiny
USE_GNOME=	cairo gdkpixbuf2 glib20 gtk40 pango

PLIST_FILES=	bin/mutiny \
		share/applications/dev.mutiny.Terminal.desktop \
		share/icons/hicolor/16x16/apps/dev.mutiny.Terminal.png \
		share/icons/hicolor/32x32/apps/dev.mutiny.Terminal.png \
		share/icons/hicolor/48x48/apps/dev.mutiny.Terminal.png \
		share/icons/hicolor/64x64/apps/dev.mutiny.Terminal.png \
		share/icons/hicolor/128x128/apps/dev.mutiny.Terminal.png \
		share/icons/hicolor/256x256/apps/dev.mutiny.Terminal.png \
		share/icons/hicolor/512x512/apps/dev.mutiny.Terminal.png \
		share/icons/hicolor/scalable/apps/dev.mutiny.Terminal.svg

post-install:
	${STAGEDIR}${PREFIX}/bin/mutiny install-desktop \
		--data-dir ${STAGEDIR}${PREFIX}/share \
		--exec ${PREFIX}/bin/mutiny

.include <bsd.port.mk>
