CRS610MI
API Reference · http://example.io
Contents
Create a new customer record
GET
 Create a new customer record /Add
Create a new customer record
10/24/26, 4:16 PM
CRS610MI — API Reference
about:blank
1/4

GET
/Add
Create a new customer record
Create a new customer record
REQUEST · Content-Type: application/json
Query Parameters
Name
Type
Required
Description
CUTM required
string
Yes
Customer template(10)
CUNM required
string
Yes
Customer name(36)
CUA1 required
string
Yes
Customer address 1(36)
CONO
number
No
Company(3)
DIVI
string
No
Division(3)
LNCD
string
No
Language(2)
CUNO
string
No
Customer number(10)
CUA2
string
No
Customer address 2(36)
CUA3
string
No
Customer address 3(36)
CUA4
string
No
Customer address 4(36)
PONO
string
No
Postal code(10)
PHNO
string
No
Telephone number 1(16)
PHN2
string
No
Telephone number 2(16)
TFNO
string
No
Facsimile number(16)
CUTP
number
No
Customer type(1)
ALCU
string
No
Search key(10)
YREF
string
No
Your reference 1(30)
YRE2
string
No
Your reference 2(30)
MAIL
string
No
E-mail address(50)
CSCD
string
No
Country code(3)
ECAR
string
No
Area/state(2)
CFC1
string
No
free field 1(10)
CFC2
number
No
Free field 2(15)
CFC3
string
No
Free field 3(3)
CFC4
string
No
Free field 4(5)
CFC5
string
No
Free field 5(1)
10/24/26, 4:16 PM
CRS610MI — API Reference
about:blank
2/4

Name
Type
Required
Description
CFC6
string
No
Free field 6(10)
CFC7
number
No
Free field 7(15)
CFC8
string
No
Free field 8(3)
CFC9
string
No
Free field 9(5)
CFC0
string
No
Free field 10(1)
CESA
string
No
SMS id(32)
STAT
string
No
Customer status(2)
PWMT
string
No
Password(10)
IVGP
string
No
Invoice group(3)
TOWN
string
No
City(20)
CUSU
string
No
Our supplier number at customer(10)
FRCO
string
No
County ID(7)
EDES
string
No
Place(10)
EALO
number
No
EAN location code(13)
RASN
string
No
Rail station(10)
SPLE
string
No
Standard point location code(10)
cono
string
No
The company context to use. Defaults to user default
divi
string
No
The division context to use. Defaults to user default
lanc
string
No
The language code to use. Defaults to user default
locale
string
No
The locale to use
timeZone
string
No
The time zone to use
maxrecs
string
No
Max number of records returned. 0 is unlimited
dateformat
string
No
Date format to use
excludeempty
string
No
When true, empty fields are omitted in response
righttrim
string
No
When true, all values are right trimmed in response
returncols
string
No
A comma separated list of column names that should be included in
the response. Defaults to all columns
format
string
No
Controls output JSON format
extendedresult
string
No
Show transaction parameters in the response
Headers
Name
Type
Required
Description
positionkey
string
No
The position in a table to start reading from
10/24/26, 4:16 PM
CRS610MI — API Reference
about:blank
3/4

RESPONSES
200 — The transaction was executed as requested
Body
Name
Type
Required
Description
results
array
No
—
wasTerminated
boolean
No
—
terminationReason
string
No
—
nrOfSuccessfullTransactions
integer
No
e.g. 1
nrOfNotProcessedTransactions
integer
No
—
nrOfFailedTransactions
integer
No
—
terminationErrorType
string
No
—
bulkJobId
string
No
—
10/24/26, 4:16 PM
CRS610MI — API Reference
about:blank
4/4
