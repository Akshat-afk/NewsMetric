"""Country names and demonyms, used to judge how wide an event's reach is."""

import re

# country: pattern of names, demonyms, capitals and abbreviations. Matching is case-sensitive.
_COUNTRIES = {
    "United States": r"California|Los Angeles|Florida|Texas|New York(?! Times)|Virginia|Chicago|U\.S\.|US|USA|United States|Americans?|Washington|White House|Pentagon",
    "United Kingdom": r"U\.K\.|UK|Britain|British|England|Scotland|Wales|Downing Street",
    "India": r"Indians?|India|New Delhi|Delhi|Mumbai|Kashmir|Kolkata|Chennai|Bengaluru|J&K|Lok Sabha|Kerala|Punjab|Bihar|Gujarat|Tamil Nadu|Uttar Pradesh|Maharashtra|Karnataka|Telangana",
    "Pakistan": r"Pakistanis?|Pakistan|Islamabad|Karachi|Lahore", "China": r"China|Chinese|Beijing|Shanghai",
    "Hong Kong": r"Hong Kong", "Taiwan": r"Taiwan(?:ese)?|Taipei", "Japan": r"Japan(?:ese)?|Tokyo",
    "South Korea": r"South Koreans?|South Korea|Seoul", "North Korea": r"North Koreans?|North Korea|Pyongyang|Kim Jong",
    "Russia": r"Russians?|Russia|Moscow|Kremlin|Putin", "Ukraine": r"Ukrain(?:e|ians?)|Kyiv|Kiev|Zelensky+",
    "Belarus": r"Belarus(?:ian)?", "Poland": r"Poland|Polish|Warsaw", "Germany": r"Germany?s?|Berlin",
    "France": r"France|French|Paris|Macron", "Italy": r"Italy|Italians?|Rome", "Spain": r"Spain|Spanish|Madrid",
    "Portugal": r"Portugal|Portuguese", "Netherlands": r"Netherlands|Dutch", "Belgium": r"Belgi(?:um|an)",
    "Switzerland": r"Switzerland|Swiss", "Austria": r"Austrians?|Austria", "Hungary": r"Hungar(?:y|ian)",
    "Czechia": r"Czech(?:ia)?", "Romania": r"Romanians?|Romania", "Bulgaria": r"Bulgarians?|Bulgaria",
    "Greece": r"Greece|Greek|Athens", "Serbia": r"Serbians?|Serbia", "Kosovo": r"Kosovo", "Croatia": r"Croatians?|Croatia",
    "Sweden": r"Sweden|Swedish", "Norway": r"Norway|Norwegian", "Finland": r"Finland|Finnish",
    "Denmark": r"Denmark|Danish|Greenland", "Ireland": r"Ireland|Irish", "Iceland": r"Iceland",
    "Turkey": r"T[uü]rkiye|Turkey|Turkish|Ankara|Istanbul", "Georgia": r"Tbilisi|Georgians",
    "Armenia": r"Armenians?|Armenia", "Azerbaijan": r"Azerbaijan", "Kazakhstan": r"Kazakhstan",
    "Israel": r"Israelis?|Israel|Netanyahu|Jerusalem|IDF", "Palestinian territories": r"Palestin(?:e|ians?)|Gaza|West Bank|Hamas",
    "Lebanon": r"Leban(?:on|ese)|Beirut|Hezbollah", "Syria": r"Syrians?|Syria|Damascus", "Iraq": r"Iraqis?|Iraq|Baghdad",
    "Iran": r"Iranians?|Iran|Tehran", "Saudi Arabia": r"Saudis?|Saudi Arabia|Riyadh", "Yemen": r"Yemenis?|Yemen|Houthis?",
    "United Arab Emirates": r"UAE|U\.A\.E\.|Emirat(?:es|i)|Dubai", "Qatar": r"Qataris?|Qatar|Doha", "Kuwait": r"Kuwait",
    "Oman": r"Oman", "Bahrain": r"Bahrain", "Jordan": r"Jordanians?|Amman", "Egypt": r"Egypt(?:ians?)?|Cairo",
    "Libya": r"Libyans?|Libya", "Tunisia": r"Tunisians?|Tunisia", "Algeria": r"Algerians?|Algeria",
    "Morocco": r"Morocc(?:o|ans?)", "Sudan": r"(?<!South )Sudan(?:ese)?|Khartoum|Darfur", "South Sudan": r"South Sudan(?:ese)?",
    "Ethiopia": r"Ethiopians?|Ethiopia", "Eritrea": r"Eritrea", "Somalia": r"Somalis?|Somalia|Mogadishu|Somaliland",
    "Kenya": r"Kenyans?|Kenya|Nairobi", "Uganda": r"Ugandans?|Uganda", "Rwanda": r"Rwandans?|Rwanda",
    "DR Congo": r"Congo(?:lese)?|DRC|Kinshasa", "Tanzania": r"Tanzanians?|Tanzania", "Mozambique": r"Mozambique",
    "Zimbabwe": r"Zimbabweans?|Zimbabwe", "Zambia": r"Zambians?|Zambia", "South Africa": r"South Africans?|South Africa",
    "Nigeria": r"Nigerians?|Nigeria|Abuja|Lagos", "Ghana": r"Ghana(?:ians?)?", "Mali": r"Malians?|Mali|Bamako",
    "Niger": r"Niger|Niamey", "Burkina Faso": r"Burkina Faso", "Senegal": r"Senegal(?:ese)?", "Cameroon": r"Cameroon",
    "Liberia": r"Liberians?|Liberia", "Afghanistan": r"Afghans?|Afghanistan|Kabul|Taliban",
    "Bangladesh": r"Bangladeshis?|Bangladesh|Dhaka", "Sri Lanka": r"Sri Lankans?|Sri Lanka|Colombo",
    "Nepal": r"Nepal(?:i|ese)?|Kathmandu", "Myanmar": r"Myanmar|Burmese|Rohingya", "Thailand": r"Thai(?:land)?|Bangkok",
    "Vietnam": r"Vietnam(?:ese)?|Hanoi", "Cambodia": r"Cambodians?|Cambodia", "Malaysia": r"Malaysians?|Malaysia",
    "Singapore": r"Singapore(?:ans?)?", "Indonesia": r"Indonesians?|Indonesia|Jakarta|Bali|Sulawesi|Sumatra",
    "Philippines": r"Philippines?|Filipinos?|Manila", "Australia": r"Australians?|Australia|Sydney|Canberra|Melbourne|Queensland",
    "New Zealand": r"New Zealand(?:ers?)?", "Canada": r"Canadians?|Canada|Ottawa|Toronto",
    "Mexico": r"Mexicans?|Mexico", "Cuba": r"Cubans?|Cuba|Havana", "Haiti": r"Haitians?|Haiti",
    "Venezuela": r"Venezuelans?|Venezuela|Caracas|Maduro", "Colombia": r"Colombians?|Colombia|Bogot[aá]",
    "Brazil": r"Brazil(?:ians?)?", "Argentina": r"Argentin(?:a|es?|ians?)|Milei", "Chile": r"Chileans?|Chile",
    "Peru": r"Peruvians?|Peru", "Ecuador": r"Ecuador", "Bolivia": r"Bolivians?|Bolivia", "Panama": r"Panama",
}
_COUNTRY_RE = {name: re.compile(rf"(?<![\w.])(?:{pattern})(?!\w)") for name, pattern in _COUNTRIES.items()}

GLOBAL_RE = re.compile(
    r"(?<!\w)(?:UN|U\.N\.|United Nations|Security Council|NATO|Nato|G7|G20|OPEC\+?|IMF|World Bank|WHO|WTO|"
    r"European Union|EU|BRICS|COP\d\d)(?!\w)|(?i:\b(?:worldwide|global(?:ly)?|world leaders|international community|"
    r"across the world|world (?:markets|economy|stocks))\b)"
)


COUNTRY_NAMES = sorted(_COUNTRIES)


def countries_in(text: str) -> set[str]:
    return {name for name, pattern in _COUNTRY_RE.items() if pattern.search(text)}
