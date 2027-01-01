"""Specific interests inside a topic, such as cricket or artificial intelligence.

Each has words to look for and, because publishers file stories in sections, a pattern for the link.
"""

import re

_INTERESTS = {
    "sport": {
        "football": ("Football (soccer)", r"Premier League|La Liga|Serie A|Bundesliga|Ligue 1|Champions League|Europa League|FIFA|UEFA|AFCON|"
                     r"[Gg]oalkeeper|[Ss]triker|[Mm]idfielder|Arsenal|Liverpool|Chelsea|Tottenham|Everton|Man(?:chester)? (?:United|City|Utd)|"
                     r"Real Madrid|Barcelona|Bayern|Juventus|Lionel Messi|Ronaldo|ISL|Women's Super League|WSL", r"/(?:football|soccer)/"),
        "cricket": ("Cricket", r"[Cc]ricket\w*|IPL|ODIs?|T20\w*|BCCI|ICC|Ashes|[Ww]ickets?|[Bb]atter|[Bb]owler|Big Bash|Hazare|Ranji|Kohli|Bumrah|Stokes", r"/cricket/|espncricinfo"),
        "tennis": ("Tennis", r"[Tt]ennis|Australian Open|Wimbledon|Roland Garros|French Open|ATP|WTA|Djokovic|Alcaraz|Sinner|Swiatek|Sabalenka|Raducanu|Gauff|United Cup", r"/tennis/"),
        "basketball": ("Basketball", r"NBA|WNBA|[Bb]asketball|Lakers|Warriors|Knicks|Celtics|Spurs history|Wembanyama|LeBron", r"/(?:nba|wnba|basketball)/"),
        "american-football": ("American football", r"NFL|[Qq]uarterback|Super Bowl|touchdown|[Cc]ollege [Ff]ootball|CFP|Rose Bowl|Sugar Bowl", r"/(?:nfl|college-football)/"),
        "motorsport": ("Motorsport", r"Formula (?:1|One|E)|F1|Grand Prix|MotoGP|NASCAR|Dakar Rally|Verstappen|Hamilton's Ferrari|Norris", r"/(?:formula1|f1|motorsport|motogp)/"),
        "rugby": ("Rugby", r"[Rr]ugby|Six Nations|All Blacks|Springboks|British and Irish Lions", r"/rugby[\w-]*/"),
        "hockey": ("Ice hockey", r"NHL|[Ii]ce hockey|Stanley Cup|World Juniors|Winter Classic", r"/nhl/|/hockey/nhl"),
        "baseball": ("Baseball", r"MLB|[Bb]aseball|World Series|Yankees|Dodgers|Mets", r"/mlb/"),
        "golf": ("Golf", r"[Gg]olf\w*|PGA|Ryder Cup|LIV|the Masters|McIlroy|Scheffler", r"/golf/"),
        "combat": ("Boxing and MMA", r"[Bb]oxing|[Bb]oxer|UFC|MMA|[Hh]eavyweight", r"/(?:boxing|mma|ufc)/"),
        "olympics": ("Athletics and Olympics", r"Olympi\w+|[Aa]thletics|[Mm]arathon|sprinter|Commonwealth Games|Asian Games|Paralympi\w+", r"/(?:olympics|athletics)/"),
        "chess": ("Chess", r"[Cc]hess|[Gg]randmaster|FIDE|Carlsen|Gukesh", r"/chess/"),
    },
    "technology": {
        "ai": ("Artificial intelligence", r"AI|A\.I\.|[Aa]rtificial intelligence|OpenAI|ChatGPT|Anthropic|Claude|Gemini|DeepSeek|Grok|[Cc]hatbots?|[Ll]anguage models?", r"/(?:ai|artificial-intelligence)/"),
        "security": ("Hacking and privacy", r"[Hh]ack\w*|[Cc]yber\w*|[Bb]reach\w*|[Mm]alware|[Rr]ansomware|[Vv]ulnerabilit\w+|[Pp]rivacy|[Ss]urveillance|[Pp]hishing", r"/security/"),
        "gadgets": ("Phones and gadgets", r"iPhones?|iPads?|Android|Pixel|Galaxy|[Ss]martphones?|[Ll]aptops?|[Ww]earables?|[Hh]eadphones|[Ss]mart ?glasses", r"/(?:gadgets|gear|reviews)/"),
        "chips": ("Chips and computing", r"[Cc]hips?|[Cc]hipmak\w+|[Ss]emiconductors?|Nvidia|TSMC|Intel|AMD|[Dd]ata cent(?:er|re)s?|[Qq]uantum", r"/semiconductors?/"),
        "social": ("Social media", r"[Ss]ocial media|TikTok|Instagram|Facebook|Meta|YouTube|Snapchat|Reddit|WhatsApp|Bluesky", r"/social-media/"),
        "gaming": ("Video games", r"[Vv]ideo ?games?|[Gg]amers?|PlayStation|Xbox|Nintendo|Steam|GTA|[Ee]sports", r"/(?:gaming|games)/"),
        "vehicles": ("Electric cars and robots", r"EVs?|[Ee]lectric (?:cars?|vehicles?)|Tesla|BYD|[Rr]obotaxis?|Waymo|[Ss]elf-driving|[Rr]obots?|[Hh]umanoids?|[Dd]rones?", r"/(?:transportation|cars|robotics)/"),
    },
    "science": {
        "space": ("Space", r"NASA|ISRO|SpaceX|[Ss]pace(?:craft|flight| station| telescope)?|[Aa]stronom\w+|[Gg]alax(?:y|ies)|Mars|[Mm]oon|[Ll]unar|[Aa]steroids?|[Rr]ockets?|[Tt]elescope", r"/space[\w-]*/"),
        "health": ("Health and medicine", r"[Hh]ealth\w*|[Cc]ancer|[Vv]accin\w+|[Dd]iseases?|[Dd]rugs?|[Pp]atients?|[Hh]ospitals?|[Oo]utbreak|[Vv]irus|[Mm]edic\w+|[Dd]octors?|NHS|[Ss]moking", r"/(?:health|medicine|wellness)[\w-]*/"),
        "climate": ("Climate and weather", r"[Cc]limate|[Ee]missions|[Ww]arming|[Hh]eatwaves?|[Rr]ecord heat|[Ss]torms?|[Rr]ainfall|[Cc]arbon|El Ni[nñ]o|[Gg]laciers?|[Rr]enewables?", r"/(?:climate|environment)[\w-]*/"),
        "wildlife": ("Animals and nature", r"[Ss]pecies|[Ww]ildlife|[Aa]nimals?|[Bb]irds?|[Ww]hales?|[Ee]lephants?|[Tt]igers?|[Ff]orests?|[Cc]oral|[Cc]onservation\w*|[Bb]iodiversity", r"/(?:wildlife|animals|plants-animals)/"),
        "past": ("Fossils and ancient history", r"[Ff]ossils?|[Dd]inosaurs?|[Aa]rchaeolog\w+|[Aa]ncient|[Pp]rehistoric|[Nn]eanderthals?|[Tt]ombs?", r"/(?:archaeology|fossils)[\w-]*/"),
        "physics": ("Physics and chemistry", r"[Pp]hysic\w+|[Qq]uantum|[Pp]articles?|[Nn]eutrinos?|[Cc]hemi\w+|[Ff]usion|[Mm]olecul\w+|[Ss]upercond\w+", r"/(?:physics|chemistry)[\w-]*/"),
    },
    "business": {
        "markets": ("Markets and investing", r"[Ss]tocks?|[Ss]hares|[Ii]nvestors?|Sensex|Nifty|Nasdaq|Dow|S&P|Wall Street|[Bb]onds?|IPOs?|[Gg]old|[Ff]unds?", r"/(?:markets?|investing|stocks?)/"),
        "trade": ("Trade and tariffs", r"[Tt]ariffs?|[Tt]rade (?:war|deal|pact|talks|tensions|agreement)|[Ee]xports?|[Ii]mports?|WTO|[Ss]anctions?", r"/trade/"),
        "economy": ("Jobs, prices and rates", r"[Ii]nflation|[Ii]nterest rates?|RBI|Fed|GDP|[Uu]nemployment|[Jj]obs?|[Ww]ages?|[Ee]conom(?:y|ic)|GST|[Tt]axe?s?|[Pp]rices?", r"/economy/"),
        "energy": ("Energy", r"[Oo]il|[Gg]as|OPEC|[Ss]olar|[Ww]ind power|[Ee]lectricity|[Ee]nergy|[Nn]uclear power|[Pp]etrol|[Cc]oal|[Ff]uel", r"/energy/"),
        "crypto": ("Crypto", r"[Cc]rypto\w*|[Bb]itcoin|[Ee]thereum|[Ss]tablecoins?|[Bb]lockchain", r"/crypto\w*/"),
        "startups": ("Start-ups and companies", r"[Ss]tart-?ups?|[Ff]unding|[Vv]enture capital|[Mm]erger|[Aa]cqui\w+|CEO|[Tt]akeover|[Ll]ayoffs?", r"/(?:startups?|companies)/"),
    },
    "culture": {
        "film": ("Film", r"[Ff]ilms?|[Mm]ovies?|[Cc]inema|Oscars?|Hollywood|Bollywood|[Bb]ox [Oo]ffice|[Aa]ctor|[Aa]ctress|[Dd]irector", r"/(?:movies?|film)/"),
        "tv": ("TV and streaming", r"TV|[Tt]elevision|Netflix|HBO|Disney|[Ss]eason \d|[Ss]tream\w+|BBC drama|[Ss]itcom|[Ss]eries", r"/(?:tv|television)/"),
        "music": ("Music", r"[Mm]usic\w*|[Aa]lbums?|[Ss]ongs?|[Ss]ingers?|[Rr]apper|Grammys?|[Cc]oncert|[Tt]our|Taylor Swift|[Bb]and|K-pop|BTS", r"/music/|pitchfork|rollingstone\.com/music"),
        "books": ("Books", r"[Bb]ooks?|[Nn]ovel\w*|[Aa]uthors?|[Ww]riters?|Booker|Pulitzer|[Pp]oet\w*|[Ll]iterary", r"/books?/"),
        "art": ("Art and theatre", r"[Mm]useums?|[Ee]xhibition|[Pp]aint\w+|[Aa]rtists?|[Tt]heat(?:re|er)|Broadway|[Mm]usical|[Gg]aller(?:y|ies)|[Dd]ance", r"/(?:arts?|theat(?:re|er)|design|dance)/"),
        "fashion": ("Fashion", r"[Ff]ashion|Vogue|[Dd]esigners?|[Rr]unway|[Cc]outure|[Mm]odel(?:s|ling)", r"/(?:fashion|style)/"),
    },
}
CATALOGUE = {topic: {key: label for key, (label, _, _) in group.items()} for topic, group in _INTERESTS.items()}
_COMPILED = {topic: [(key, re.compile(rf"(?<!\w)(?:{words})(?!\w)"), re.compile(link, re.I)) for key, (_, words, link) in group.items()]
             for topic, group in _INTERESTS.items()}


def interests_in(topic: str, articles: list) -> list[str]:
    """Interests that at least a third of the event's articles are about. Only those of the event's own topic."""
    found = []
    for key, words, link in _COMPILED.get(topic, ()):
        hits = sum(bool(link.search(a.url) or words.search(a.title) or len(words.findall(a.summary)) > 1) for a in articles)
        if hits >= max(1, len(articles) / 3):
            found.append(key)
    return found
