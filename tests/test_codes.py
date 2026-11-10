from app.core.codes import COLUMN_DOMAIN, Codes, default_codes

TABLES = {
    "CSCD": ["US", "SE"],
    "aliases": {
        "country": {"US": ["USA", "U.S.", "UNITED STATES"], "SE": ["SWEDEN", "SVERIGE"]},
        "currency": {"USD": ["$", "US$"]},
        "status": {"A": ["ACTIVE"]},
    },
}
CODES = Codes.from_tables(TABLES)


def test_canonical_maps_known_spellings():
    assert CODES.canonical("country", "USA") == "US"
    assert CODES.canonical("country", "U.S.") == "US"
    assert CODES.canonical("country", "sweden") == "SE"
    assert CODES.canonical("country", "US") == "US"


def test_symbols_match_by_their_raw_text():
    assert CODES.canonical("currency", "$") == "USD"
    assert CODES.canonical("currency", "US$") == "USD"


def test_unknown_values_come_back_unchanged():
    assert CODES.canonical("country", "FRANCE") == "FRANCE"
    assert CODES.canonical("country", " atlantis ") == " atlantis "
    assert CODES.canonical("country", "") == ""


def test_canonical_is_independent_of_what_the_tenant_allows():
    """Meaning is vocabulary; whether the tenant uses it is validation's job."""
    assert CODES.canonical("country", "SWEDEN") == "SE"  # SE is allowed here
    assert CODES.canonical("currency", "EURO") == "EURO"  # no EUR entry in this table


def test_domain_for_columns():
    assert CODES.domain_for("CSCD") == "country"
    assert CODES.domain_for("stat") == "status"
    assert CODES.domain_for("TEPY") == "payment"
    assert CODES.domain_for("FACI") is None
    assert set(COLUMN_DOMAIN.values()) == {"country", "currency", "uom", "status", "payment", "account"}


def test_default_codes_is_the_catalogue_vocabulary():
    codes = default_codes()

    assert codes.canonical("country", "USA") == "US"
    assert codes.canonical("country", "CANADA") == "CA"  # the union score used to know alone
    assert codes.canonical("country", "SVERIGE") == "SE"  # the variant transforms knew
    assert codes.canonical("payment", "NET 30") == "NET30"
    assert codes.canonical("account", "CORP.") == "CORP"
